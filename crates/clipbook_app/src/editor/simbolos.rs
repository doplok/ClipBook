//! Symbols no editor: criar, colocar no frame e mexer (mover, girar, tamanho, formato).
//!
//! Com o Laço, um toque escolhe uma instância. As mudanças valem na hora; cada arrasto (ou cada
//! opção) vira um passo do desfazer.

use std::collections::HashMap;

use clipbook_ferramentas::{Flutuante, Moldura};
use clipbook_nucleo::{Caixa, Camada, Desenho, Filtros, Formato, Instancia, ModoSimbolo, Mudanca, Retangulo, MALHA, MAX_NIVEIS};
use clipbook_render::{chave, quadro, simbolos_na_miniatura, Cache};
use eframe::egui::{self, pos2, vec2, Align2, Color32, ColorImage, CornerRadius, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui};

use super::alcas::{self, PegaAlca};
use super::menu::cabecalho;
use super::{Editor, Ferramenta};
use crate::icones::{self, Icone};
use crate::tema::*;

pub(super) mod biblioteca;
pub(super) mod cartoes;
pub(super) mod dentro;
pub(super) mod folha_sprites;
mod presos;
pub(super) mod trazer;

pub(super) const AZUL: Color32 = Color32::from_rgb(0x17, 0x69, 0xD2);
/// Dois toques no mesmo symbol abrem por dentro.
pub(super) const DOIS_TOQUES: f64 = 0.4;
const ALCA: f32 = 11.0;
/// Velocidades da animação de dentro, no modo Clipe.
const VELOCIDADES: [(f64, &str); 3] = [(0.5, "½×"), (1.0, "1×"), (2.0, "2×")];

/// A instância escolhida: frame, camada e posição no frame.
#[derive(Clone, Copy, PartialEq)]
struct Escolha {
    frame: u32,
    camada: usize,
    i: usize,
}

pub(super) enum Pega {
    Corpo([f64; 2]),
    /// Girar, esticar ou mudar o pivô: como estava, e onde o dedo encostou.
    Alca(PegaAlca, Moldura, [f64; 2]),
    Ponto(usize),
}

/// O que o nome digitado vai batizar.
pub(super) enum Nomear {
    /// O que está no Laço vira symbol.
    Selecao,
    /// Frames marcados (camada, primeira e última célula).
    Frames(usize, usize, usize),
    Renomear(u64),
    /// O desenho para uma camada Tweening, na hora do Animar.
    Animado,
    /// Pasta nova; o symbol, se houver, já vai para ela.
    NovaPasta(Option<u64>),
    RenomearPasta(u64),
}

pub(super) enum Janela {
    Nome(Nomear, String, bool),
    Mais,
}

#[derive(Default)]
pub(super) struct Simbolos {
    escolha: Option<Escolha>,
    pub(super) pega: Option<(Pega, Instancia)>,
    /// Camadas antes do arrasto ou do slider em andamento.
    pub(super) antes: Option<Vec<Camada>>,
    ultimo_toque: f64,
    pub gaveta: bool,
    pub janela: Option<Janela>,
    pub cartao: Option<cartoes::Cartao>,
    /// O symbol que o cartão mostra: ao andar na timeline, ele continua escolhido.
    do_cartao: Option<u64>,
    avancar_ao_escolher: bool,
    por_canal: bool,
    filtros_copiados: Option<Filtros>,
    pub copiada: Option<Instancia>,
    recentes: Vec<u64>,
    dicas: u8,
    pub cache: Cache,
    minis: HashMap<(u8, u64, u64), TextureHandle>,
    pub niveis: Vec<dentro::Nivel>,
    pub biblioteca: biblioteca::Biblioteca,
    pub trazer: Option<trazer::Trazer>,
    pub folha: folha_sprites::EstadoFolha,
}

impl Simbolos {
    /// Um symbol mudou por dentro: o que estava calculado não vale mais.
    pub fn limpar(&mut self) {
        self.cache.limpar();
        self.minis.clear();
    }
}

impl Editor {
    // ------------------------------------------------------------ a instância escolhida

    /// (célula, posição, instância como aparece no frame) da escolhida, se ainda vale. Numa camada
    /// Tweening é sempre o symbol dela, se aparece neste instante.
    pub(super) fn simbolo_escolhido(&self) -> Option<(usize, usize, Instancia)> {
        if self.tween_escolhida() {
            let vale = !self.tocando && self.projeto.camadas[self.camada].visivel;
            return self.projeto.tween_em(self.camada, self.instante()).filter(|_| vale).map(|i| (0, 0, i));
        }
        let e = self.simbolos.escolha?;
        let cel = self.celula_atual()?;
        let vale = e.frame == self.frame && e.camada == self.camada && self.ferramenta == Ferramenta::Laco && !self.tocando && !self.inbetween_em_uso() && self.selecao.is_none();
        let (viva, _) = self.projeto.celula_viva(self.camada, self.frame).filter(|_| vale)?;
        Some((cel, e.i, viva.simbolos.get(e.i)?.clone()))
    }

    pub(super) fn escolher_simbolo(&mut self, i: usize) {
        self.confirmar_selecao();
        self.laco.clear();
        self.ferramenta = Ferramenta::Laco;
        self.painel_aberto = false;
        self.simbolos.escolha = Some(Escolha { frame: self.frame, camada: self.camada, i });
    }

    pub(super) fn soltar_simbolo(&mut self) {
        self.firmar_simbolo();
        (self.simbolos.escolha, self.simbolos.pega) = (None, None);
    }

    /// O frame de dentro que a instância mostra agora.
    fn quadro_agora(&self, i: &Instancia) -> u32 {
        let t = self.projeto.celula_viva_em(self.camada, self.instante()).map_or(0, |(_, t)| t);
        quadro(&self.projeto, i, t)
    }

    fn caixa_do_simbolo(&self, id: u64) -> Caixa {
        let (w, h) = (self.projeto.largura as f64, self.projeto.altura as f64);
        let vazio = [w * 0.4, h * 0.4, w * 0.6, h * 0.6];
        self.simbolos.cache.caixa(&self.projeto, id).filter(|c| c[2] > c[0] && c[3] > c[1]).unwrap_or(vazio)
    }

    fn caixa_da_instancia(&self, i: &Instancia) -> Caixa {
        i.formato.as_ref().and_then(|f| f.caixa()).unwrap_or_else(|| self.caixa_do_simbolo(i.simbolo))
    }

    /// Muda a escolhida na hora. O passo do desfazer só entra em [`Self::firmar_simbolo`].
    pub(super) fn mudar_simbolo(&mut self, f: impl FnOnce(&mut Instancia)) {
        let Some((_, k, mut i)) = self.simbolo_escolhido() else { return };
        let c = self.camada;
        if self.camada_bloqueada(c) {
            return;
        }
        if self.simbolos.antes.is_none() {
            self.simbolos.antes = Some(self.projeto.camadas.clone());
        }
        if self.tween_escolhida() {
            let era = i.clone();
            f(&mut i);
            let t = self.instante();
            self.projeto.mexer_no_frame(c, t, |v| {
                // os frames de dentro continuam de onde estão, a não ser que `f` tenha mudado algum
                let b = v[0].clone();
                if i.toca_igual(&era) {
                    i.tocar_como(&b);
                } else if i.ini == era.ini {
                    i.ini = b.ini;
                }
                v[0] = i;
            });
            self.recompor = true;
            return;
        }
        // quem está preso em alguém pode ir junto, e uma camada que anda menos muda de lugar na tela
        let tudo = self.projeto.camadas.iter().any(|c| c.tem_presos() || c.mascara.is_some()) || self.na_cena(c).is_some();
        let antes = if tudo { Retangulo::default() } else { self.lugar_na_tela(&i) };
        f(&mut i);
        let depois = if tudo { Retangulo::default() } else { self.lugar_na_tela(&i) };
        self.projeto.mexer_no_frame(c, self.frame, |v| v[k] = i);
        self.sujo_extra(antes.uniao(&depois));
        self.recompor |= tudo;
    }

    fn lugar_na_tela(&self, i: &Instancia) -> Retangulo {
        let v = self.pedaco.cena();
        let f = self.simbolos.cache.folha(&self.projeto, i, self.quadro_agora(i), 1.0, [v.x0, v.y0, v.x1, v.y1]);
        Retangulo::novo(f.x, f.y, f.x + f.w, f.y + f.h)
    }

    pub(super) fn firmar_simbolo(&mut self) {
        let Some(antes) = self.simbolos.antes.take() else { return };
        if antes != self.projeto.camadas {
            self.avisar_keyframe(&antes);
            self.historico.registrar(Mudanca::Estrutura { antes, depois: self.projeto.camadas.clone() });
            self.mudou_estrutura(self.agora);
        }
    }

    /// Com um arrasto na mão, o desfazer espera soltar.
    pub(super) fn simbolo_na_mao(&self) -> bool {
        self.simbolos.pega.is_some()
    }

    pub(super) fn mudar_e_firmar(&mut self, f: impl FnOnce(&mut Instancia)) {
        self.mudar_simbolo(f);
        self.firmar_simbolo();
    }

    // ------------------------------------------------------------ colocar e criar

    /// Pode pôr o symbol `id` aqui? Senão, o motivo.
    pub(super) fn pode_colocar(&self, id: u64) -> Result<(), String> {
        let cam = &self.projeto.camadas[self.camada];
        if cam.travada {
            return Err(tf!("A camada {} está travada", cam.nome));
        }
        if !cam.visivel {
            return Err(tf!("A camada {} está escondida", cam.nome));
        }
        if cam.tweening() {
            return Err(t!("Cada camada Tweening tem um symbol só. Escolha uma camada normal.").into());
        }
        self.pode_entrar(id)
    }

    /// O symbol `id` pode ficar dentro do que está aberto?
    pub(super) fn pode_entrar(&self, id: u64) -> Result<(), String> {
        let niveis = &self.simbolos.niveis;
        let Some(dentro) = niveis.last().map(|n| n.simbolo) else { return Ok(()) };
        if niveis.iter().any(|n| n.simbolo == id || self.projeto.contem_simbolo(id, n.simbolo)) {
            return Err(t!("Um symbol não pode ficar dentro dele mesmo.").into());
        }
        if !self.projeto.pode_conter(dentro, id, niveis.len()) {
            return Err(tf!("Limite de {MAX_NIVEIS} symbols um dentro do outro.", MAX_NIVEIS = MAX_NIVEIS));
        }
        Ok(())
    }

    pub(super) fn usou_simbolo(&mut self, id: u64) {
        self.simbolos.recentes.retain(|r| *r != id);
        self.simbolos.recentes.insert(0, id);
    }

    /// Põe o symbol no meio do canvas (ou da câmera), no frame atual.
    pub(super) fn colocar_simbolo(&mut self, id: u64) {
        let i = Instancia { p: self.pose_agora().c, ..Instancia::nova(id, self.projeto.centro_do_simbolo(id)) };
        if self.colocar_instancia(i) {
            let nome = self.projeto.simbolo(id).map(|s| s.nome.clone()).unwrap_or_default();
            self.aviso_pendente = Some(tf!("{nome} entrou neste frame", nome = nome));
        }
    }

    pub(super) fn colocar_instancia(&mut self, i: Instancia) -> bool {
        self.tocando = false;
        self.confirmar_selecao();
        self.soltar_simbolo();
        if self.projeto.simbolo(i.simbolo).is_none() {
            return false;
        }
        if let Err(e) = self.pode_colocar(i.simbolo) {
            self.aviso_pendente = Some(e);
            return false;
        }
        let (c, f, id) = (self.camada, self.frame, i.simbolo);
        let mut lugar = 0;
        self.estrutura(self.agora, |p| {
            p.preparar_celula(c, f);
            p.mexer_no_frame(c, f, |v| {
                v.push(i);
                lugar = v.len() - 1;
            });
        });
        self.usou_simbolo(id);
        self.escolher_simbolo(lugar);
        true
    }

    /// O que está contornado no Laço vira um symbol, no mesmo lugar.
    pub(super) fn virar_simbolo(&mut self, nome: &str) {
        self.virar_simbolo_ou_tween(nome, false);
    }

    /// "Virar Tweening", no Laço (relatório 4.3): o pedaço vira symbol numa camada Tweening nova,
    /// logo acima, já pronto para mover.
    pub(super) fn virar_tweening(&mut self) -> Option<String> {
        if self.desenhando_para_tween() {
            self.pedir_nome_do_animado(); // já é o symbol de uma
            return None;
        }
        if !self.cabe_tweening() {
            return None;
        }
        let nome = self.projeto.nome_livre_de(&tf!("Tweening {}", self.projeto.camadas.iter().filter(|c| c.tweening()).count() + 1));
        self.virar_simbolo_ou_tween(&nome, true);
        None
    }

    fn virar_simbolo_ou_tween(&mut self, nome: &str, tween: bool) {
        if self.projeto.camadas.get(self.camada).is_some_and(|c| c.background) {
            self.aviso_pendente = Some(t!("O fundo não vira symbol. Copie o desenho para outra camada antes.").into());
            return;
        }
        let Some(sel) = self.selecao.take() else { return };
        self.arrasto_sel = None;
        if self.edicao_texto.take().is_some() {
            self.teclado.fechar();
        }
        let (d, desvio) = self.carimbo_inteiro(&sel.flut);
        let Some(r) = d.caixa() else {
            self.selecao = Some(sel);
            self.aviso_pendente = Some(t!("Não há nada desenhado aí.").into());
            return;
        };
        let (c, f, agora) = (sel.camada, sel.frame, self.agora);
        self.historico.abrir_grupo();
        // o buraco que ficou no desenho
        if let (Some(id), Some(orig)) = (sel.desenho, &sel.original) {
            if !sel.ret_origem.vazio() && self.historico.pixels(id, orig, &self.projeto.desenhos[&id]) {
                self.mudou_desenho(id, agora);
            }
        }
        let mut lugar = 0;
        let mut nova = None;
        let simbolo = self.historico.tudo(&mut self.projeto, |p| {
            let id = p.adicionar_desenho(d);
            let camadas = p.camada_de_um_frame(clipbook_nucleo::Celula::com(id, 1));
            let s = p.adicionar_simbolo(nome, camadas);
            let centro = [(r.x0 + r.x1) as f64 / 2.0, (r.y0 + r.y1) as f64 / 2.0];
            let i = Instancia { p: [centro[0] + desvio[0], centro[1] + desvio[1]], ..Instancia::nova(s, centro) };
            if tween {
                nova = Some(p.nova_tweening(c, i, f as f64));
                return s;
            }
            let cel = p.preparar_celula(c, f);
            lugar = p.camadas[c].celulas[cel].simbolos.len();
            match p.camadas[c].celulas[cel].desenho {
                // os frames vinculados também perderam o pedaço: o symbol entra em todos. Se não
                // sobrou nada no desenho, o frame fica só com o symbol.
                Some(d) => {
                    let vazio = p.desenhos[&d].esta_vazio();
                    p.instancia_no_desenho(d, &i, (c, cel), vazio);
                }
                None => p.mexer_simbolos(c, cel, |v| v.push(i)),
            }
            s
        });
        self.historico.fechar_grupo();
        self.fechar_camada_conteudo(true);
        self.mudou_estrutura(agora);
        self.usou_simbolo(simbolo);
        if let Some(nova) = nova {
            self.escolher_camada(nova);
            self.fracao = 0.0;
            self.rolar_ate_a_camada(nova);
            self.aviso_pendente = Some(t!("Virou uma camada Tweening. Ande na timeline e arraste.").into());
            return;
        }
        self.escolher_simbolo(lugar);
        self.aviso_pendente = Some(tf!("{nome} está na Biblioteca", nome = nome));
    }

    /// A seleção num desenho do tamanho do canvas. O que passava da borda vem para o meio; o
    /// segundo valor leva de volta ao lugar.
    fn carimbo_inteiro(&self, flut: &Flutuante) -> (Desenho, [f64; 2]) {
        let (w, h) = (self.projeto.largura as f32, self.projeto.altura as f32);
        let mut f = flut.clone();
        let pontos = f.contorno();
        let lado = |c: usize, maior: bool| pontos.iter().map(|p| p[c]).fold(if maior { f32::MIN } else { f32::MAX }, |a, b| if maior { a.max(b) } else { a.min(b) });
        let (x0, y0, x1, y1) = (lado(0, false), lado(1, false), lado(0, true), lado(1, true));
        let mut desvio = [0.0; 2];
        if x0 < 0.0 || y0 < 0.0 || x1 > w || y1 > h {
            let d = [((x0 + x1 - w) / 2.0).round(), ((y0 + y1 - h) / 2.0).round()];
            f.centro = [f.centro[0] - d[0], f.centro[1] - d[1]];
            desvio = [d[0] as f64, d[1] as f64];
        }
        let mut d = self.projeto.desenho_vazio();
        f.carimbar(&mut d, &self.projeto.area());
        (d, desvio)
    }

    fn virar_simbolo_de_frames(&mut self, nome: &str, (camada, de, ate): (usize, usize, usize)) {
        let agora = self.agora;
        self.confirmar_selecao();
        let frame = self.projeto.camadas[camada].inicio_da_celula(de);
        let id = self.historico.tudo(&mut self.projeto, |p| p.frames_para_simbolo(camada, de, ate, nome));
        self.linhas.sair_de_selecionar();
        self.camada = camada;
        self.mudou_estrutura(agora);
        self.usou_simbolo(id);
        self.ir_para(frame);
        self.escolher_simbolo(0);
        self.aviso_pendente = Some(tf!("{nome} está na Biblioteca", nome = nome));
    }

    /// O botão verde: a seleção vira symbol. Desenhando para uma camada Tweening, o desenho já é
    /// um: só falta o nome.
    fn pedir_nome_da_selecao(&mut self) {
        if self.desenhando_para_tween() {
            return self.pedir_nome_do_animado();
        }
        self.simbolos.janela = Some(Janela::Nome(Nomear::Selecao, String::new(), true));
    }

    /// Frames marcados que podem virar um symbol: uma camada só, um do lado do outro.
    pub(super) fn pedir_nome_dos_frames(&mut self, v: (usize, usize, usize)) {
        if self.desenhando_para_tween() {
            return self.pedir_nome_do_animado();
        }
        if !self.camada_bloqueada(v.0) {
            self.simbolos.janela = Some(Janela::Nome(Nomear::Frames(v.0, v.1, v.2), String::new(), true));
        }
    }

    /// A escolhida vira pixels e solta do symbol.
    fn simbolo_em_desenho(&mut self) {
        let Some((cel, k, _)) = self.simbolo_escolhido() else { return };
        self.firmar_simbolo();
        let (camada, agora) = (self.camada, self.agora);
        let no = self.projeto.camadas[camada].celulas[cel].laco;
        let cache = &self.simbolos.cache;
        let laco: Vec<bool> = self.projeto.camadas[camada].celulas.iter().enumerate().map(|(i, c)| i == cel || (no.is_some() && c.laco == no)).collect();
        self.historico.tudo(&mut self.projeto, |p| {
            clipbook_render::virar_desenho(p, cache, &|dono, c, i, j, _| dono.is_none() && c == camada && laco[i] && j == k);
        });
        self.simbolos.escolha = None;
        self.mudou_estrutura(agora);
        self.aviso_pendente = Some(t!("Virou desenho comum e soltou do symbol").into());
    }

    // ------------------------------------------------------------ dedo no canvas

    /// A instância mais de cima neste ponto: primeiro na camada atual, depois nas outras.
    fn simbolo_no_ponto(&self, q: [f64; 2], raio: f64) -> Option<(usize, usize)> {
        let n = self.projeto.camadas.len();
        let ordem = std::iter::once(self.camada).chain((0..n).rev().filter(|&c| c != self.camada));
        for c in ordem {
            let cam = &self.projeto.camadas[c];
            let Some((cel, t)) = self.projeto.celula_viva_em(c, self.instante()).filter(|_| cam.visivel && !cam.travada) else { continue };
            let q = self.noutra_camada(self.camada, c, q);
            let toca = |i: &Instancia| self.simbolos.cache.toca(&self.projeto, i, quadro(&self.projeto, i, t), q, raio);
            if let Some(i) = cel.simbolos.iter().rposition(toca) {
                return Some((c, i));
            }
        }
        None
    }

    /// Pivô e alças do symbol, como uma seleção do Laço. Na perspectiva e na grade não há.
    fn moldura_do_simbolo(&self, i: &Instancia) -> Moldura {
        let k = self.caixa_do_simbolo(i.simbolo);
        let v = [i.c[0] - (k[0] + k[2]) / 2.0, i.c[1] - (k[1] + k[3]) / 2.0];
        let m = Moldura { c: [0.0; 2], rot: i.rot, e: [i.sx.abs().max(1e-6), i.sy.abs().max(1e-6)], espelho: [i.sx < 0.0, i.sy < 0.0], lado: [k[2] - k[0], k[3] - k[1]], v };
        let p = m.pivo();
        Moldura { c: [i.p[0] - p[0], i.p[1] - p[1]], ..m }
    }

    /// A instância com o giro, o tamanho ou o pivô da moldura. `fixo` = ponto da moldura que não
    /// se mexeu.
    fn por_moldura(&self, i: &Instancia, pega: PegaAlca, m: &Moldura, fixo: [f64; 2]) -> Instancia {
        let k = self.caixa_do_simbolo(i.simbolo);
        let meio = [(k[0] + k[2]) / 2.0, (k[1] + k[3]) / 2.0];
        let dentro = |v: [f64; 2]| [v[0] + meio[0], v[1] + meio[1]];
        let sinal = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
        match pega {
            PegaAlca::Pivo => i.com_pivo(dentro(m.v)),
            PegaAlca::Giro => Instancia { rot: normal(m.rot), ..i.clone() },
            PegaAlca::Tamanho(_) => {
                let mut n = Instancia { sx: m.e[0] * sinal(i.sx), sy: m.e[1] * sinal(i.sy), ..i.clone() };
                let (a, b) = (i.levar(dentro(fixo)), n.levar(dentro(fixo)));
                n.p = [n.p[0] + a[0] - b[0], n.p[1] + a[1] - b[1]];
                n
            }
        }
    }

    /// Laço com symbols. `true` = o toque foi com eles.
    pub(super) fn usar_simbolo(&mut self, ctx: &egui::Context, resp: &egui::Response, para_canvas: &impl Fn(Pos2) -> Pos2, para_tela: &impl Fn([f32; 2]) -> Pos2) -> bool {
        if self.selecao.is_some() || !self.laco.is_empty() {
            return false;
        }
        let no_canvas = |p: Pos2| {
            let c = para_canvas(p);
            [c.x as f64, c.y as f64]
        };
        // 14 dp na tela, em pixels do canvas
        let px = (para_canvas(pos2(100.0, 0.0)) - para_canvas(Pos2::ZERO)).length() as f64 / 100.0;
        let raio = (14.0 * px).min(60.0);
        let escolhido = self.simbolo_escolhido();
        if self.tw.prendendo {
            if let Some(m) = resp.interact_pointer_pos().filter(|_| resp.clicked()) {
                self.prender_no_ponto(no_canvas(m), raio);
            }
            return true;
        }
        if resp.clicked() {
            let Some(m) = resp.interact_pointer_pos() else { return false };
            let q = no_canvas(m);
            let achado = self.simbolo_no_ponto(q, raio);
            let mesmo = escolhido.as_ref().is_some_and(|(_, k, i)| achado == Some((self.camada, *k)) || (achado.is_none() && self.dentro_do_contorno(i, q)));
            let rapido = self.agora - self.simbolos.ultimo_toque < DOIS_TOQUES;
            self.simbolos.ultimo_toque = self.agora;
            let pivo = escolhido.as_ref().filter(|(.., i)| i.formato.is_none()).map(|(.., i)| self.moldura_do_simbolo(i)).filter(|m| alcas::no_pivo(m, q, px));
            if let Some(m) = pivo {
                // dois toques no pivô: volta ao centro; no centro, abre o symbol
                if rapido && m.pivo_no_centro() {
                    self.abrir_escolhido();
                } else if rapido {
                    let k = self.caixa_do_simbolo(escolhido.unwrap().2.simbolo);
                    self.mudar_e_firmar(|i| *i = i.com_pivo([(k[0] + k[2]) / 2.0, (k[1] + k[3]) / 2.0]));
                }
                return true;
            }
            if mesmo {
                if rapido {
                    self.abrir_escolhido();
                }
                return true;
            }
            if let Some((c, k)) = achado {
                self.soltar_simbolo();
                self.escolher_camada(c);
                if !self.tween_escolhida() {
                    self.escolher_simbolo(k);
                }
                return true;
            }
            self.soltar_simbolo();
            return escolhido.is_some();
        }
        let Some((_, k, i)) = escolhido else { return false };
        if resp.drag_started() {
            let m = ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()).unwrap_or_default();
            let q = no_canvas(m);
            self.eixo.soltar();
            self.simbolos.pega = self.pegar(&i, k, m, q, (raio, px), para_tela).map(|p| (p, i));
            if self.simbolos.pega.is_none() {
                // de um symbol de Tweening para outro, o mesmo arrasto já leva
                let outro = self.simbolo_no_ponto(q, raio).map(|e| e.0).filter(|&c| self.tween_escolhida() && c != self.camada && self.projeto.camadas[c].tweening());
                self.soltar_simbolo();
                if let Some(c) = outro {
                    let q = self.noutra_camada(self.camada, c, q);
                    self.escolher_camada(c);
                    self.simbolos.pega = self.simbolo_escolhido().map(|e| (Pega::Corpo(q), e.2));
                }
            }
            return true;
        }
        if let (Some((pega, z)), Some(m)) = (&self.simbolos.pega, resp.interact_pointer_pos()) {
            let (z, q) = (z.clone(), no_canvas(m));
            let nova = match *pega {
                Pega::Corpo(o) => {
                    let d = self.com_eixo(z.p, [q[0] - o[0], q[1] - o[1]], px);
                    Instancia { p: [z.p[0] + d[0], z.p[1] + d[1]], ..z }
                }
                Pega::Alca(pega, m, de) => {
                    let (n, fixo) = alcas::arrastar(pega, &m, de, q, px);
                    self.por_moldura(&z, pega, &n, fixo)
                }
                Pega::Ponto(n) => {
                    // a partir de onde está, para a perspectiva parar antes de dobrar
                    let mut i = self.simbolo_escolhido().map_or(z, |e| e.2);
                    let q = i.trazer(q);
                    if let Some(f) = &mut i.formato {
                        f.mover(n, q);
                    }
                    i
                }
            };
            self.mudar_simbolo(|i| *i = nova);
        }
        if self.simbolos.pega.is_some() && !resp.dragged() {
            self.eixo.soltar();
            self.simbolos.pega = None;
            self.firmar_simbolo();
        }
        true
    }

    /// O dedo virou gesto de zoom: o arrasto para onde está.
    pub(super) fn largar_simbolo(&mut self) {
        if self.simbolos.pega.take().is_some() | self.tw.largar() {
            if let Some(antes) = self.simbolos.antes.take() {
                self.projeto.camadas = antes;
                self.recompor = true;
            }
        }
    }

    fn dentro_do_contorno(&self, i: &Instancia, q: [f64; 2]) -> bool {
        let v = i.contorno(&self.caixa_da_instancia(i), 10);
        dentro_do_poligono(&v, q)
    }

    fn pegar(&self, i: &Instancia, k: usize, m: Pos2, q: [f64; 2], (raio, px): (f64, f64), para_tela: &impl Fn([f32; 2]) -> Pos2) -> Option<Pega> {
        let tela = |q: [f64; 2]| para_tela(no_f32(q));
        if let Some(f) = &i.formato {
            let d = |n: &usize| tela(i.levar(f.pontos()[*n])).distance(m);
            if let Some(n) = (0..f.pontos().len()).filter(|n| d(n) < 26.0).min_by(|a, b| d(a).total_cmp(&d(b))) {
                return Some(Pega::Ponto(n));
            }
        } else {
            let moldura = self.moldura_do_simbolo(i);
            if let Some(a) = alcas::pegar(&moldura, q, px) {
                return Some(Pega::Alca(a, moldura, q));
            }
        }
        (self.dentro_do_contorno(i, q) || self.simbolo_no_ponto(q, raio) == Some((self.camada, k))).then_some(Pega::Corpo(q))
    }

    /// O laço deu a volta num symbol e não pegou desenho nenhum: escolhe o symbol.
    pub(super) fn laco_em_simbolo(&mut self, laco: &[[f32; 2]]) -> bool {
        let Some((cel, _)) = self.projeto.celula_viva(self.camada, self.frame) else { return false };
        let v: Vec<[f64; 2]> = laco.iter().map(|q| [q[0] as f64, q[1] as f64]).collect();
        let meio = |i: &Instancia| {
            let c = self.caixa_do_simbolo(i.simbolo);
            i.em([(c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0])
        };
        let achado = cel.simbolos.iter().rposition(|i| dentro_do_poligono(&v, meio(i)));
        drop(cel);
        if let Some(i) = achado {
            self.escolher_simbolo(i);
        }
        achado.is_some()
    }

    /// Pincel, borracha ou balde em cima de um symbol: explica como editar (poucas vezes).
    pub(super) fn dica_de_simbolo(&mut self, q: Pos2) {
        if self.simbolos.dicas >= 3 {
            return;
        }
        let Some((cel, t)) = self.projeto.celula_viva(self.camada, self.frame) else { return };
        let q = [q.x as f64, q.y as f64];
        if cel.simbolos.iter().any(|i| self.simbolos.cache.toca(&self.projeto, i, quadro(&self.projeto, i, t), q, 0.0)) {
            self.simbolos.dicas += 1;
            self.aviso_pendente = Some(t!("Dois toques com o Laço para editar o symbol").into());
        }
    }

    pub(super) fn desenhar_simbolo(&mut self, p: &egui::Painter, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        let Some((_, k, i)) = self.simbolo_escolhido() else { return };
        let tela = |q: [f64; 2]| para_tela(no_f32(q));
        // para o roteiro de teste
        self.linhas.lugares.alcas.clear();
        if self.tw.prendendo {
            return self.desenhar_quem_pode_levar(p, para_tela);
        }
        self.desenhar_presos(p, k, &i, para_tela);
        let mut v: Vec<Pos2> = i.contorno(&self.caixa_da_instancia(&i), 10).into_iter().map(tela).collect();
        v.push(v[0]);
        p.add(Shape::line(v.clone(), Stroke::new(4.0, Color32::from_white_alpha(150))));
        p.add(Shape::line(v, Stroke::new(2.0, AZUL)));
        let alca = |c: Pos2, r: f32, cor: Color32| {
            p.circle(c, r, cor, Stroke::new(2.5, AZUL));
        };
        self.linhas.lugares.pontos.clear();
        match &i.formato {
            Some(f) => {
                let pts: Vec<Pos2> = f.pontos().iter().map(|&q| tela(i.levar(q))).collect();
                if matches!(f, Formato::Malha { .. }) {
                    let fina = Stroke::new(1.0, AZUL.gamma_multiply(0.6));
                    for k in 0..pts.len() {
                        if k % MALHA + 1 < MALHA {
                            p.line_segment([pts[k], pts[k + 1]], fina);
                        }
                        if k + MALHA < pts.len() {
                            p.line_segment([pts[k], pts[k + MALHA]], fina);
                        }
                    }
                }
                pts.iter().for_each(|&c| alca(c, if pts.len() > 4 { 7.5 } else { ALCA }, Color32::WHITE));
                self.linhas.lugares.pontos = pts;
            }
            None => {
                let m = self.moldura_do_simbolo(&i);
                let px = 100.0 / (para_tela([100.0, 0.0]) - para_tela([0.0, 0.0])).length().max(1e-6) as f64;
                let pega = match &self.simbolos.pega {
                    Some((Pega::Alca(a, ..), _)) => Some(*a),
                    _ => None,
                };
                let lugar = alcas::desenhar(p, &m, px, para_tela, AZUL, pega);
                self.linhas.lugares.guardar_alcas(lugar);
                if let (Some(PegaAlca::Tamanho(_)), Some(d)) = (pega, p.ctx().input(|i| i.pointer.latest_pos())) {
                    alcas::medida(p, d, m.e);
                }
            }
        }
    }

    // ------------------------------------------------------------ botão da direita e gaveta

    /// Botão Symbols, na direita do canvas. Com algo no Laço, vira "Virar symbol".
    pub(super) fn aba_dos_simbolos(&mut self, ctx: &egui::Context) {
        let area = self.area_canvas;
        if self.simbolos.gaveta {
            return self.gaveta(ctx);
        }
        let virar = self.selecao.is_some() && self.edicao_texto.is_none();
        let r = Rect::from_min_size(pos2(area.max.x - 40.0, area.center().y - 27.0), vec2(40.0, 54.0));
        let resp = egui::Area::new(Id::unique("aba_simbolos"))
            .fixed_pos(r.min)
            .order(egui::Order::Middle)
            .fade_in(false)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(r.size(), Sense::click());
                let p = ui.painter();
                let tinta = if virar { Color32::BLACK } else { TEXTO };
                p.rect_filled(r, CornerRadius { nw: 16, sw: 16, ne: 0, se: 0 }, if virar { DESTAQUE } else { PAINEL.gamma_multiply(0.96) });
                if virar {
                    icones::desenhar(p, icones::area(r.center() + vec2(1.0, -9.0), 20.0), Icone::Symbols, tinta);
                    icones::desenhar(p, icones::area(r.center() + vec2(1.0, 14.0), 14.0), Icone::Mais, tinta);
                } else {
                    icones::desenhar(p, icones::area(r.center() + vec2(1.0, 0.0), 24.0), Icone::Symbols, tinta);
                }
                resp
            })
            .inner
            .on_hover_text(if virar { t!("Criar symbol") } else { t!("Symbols") });
        self.linhas.lugares.botoes.insert("aba", r.center());
        if resp.clicked() && virar {
            self.pedir_nome_da_selecao();
        } else if resp.clicked() {
            self.soltar_simbolo();
            (self.simbolos.gaveta, self.painel_aberto) = (true, false);
        }
    }

    fn gaveta(&mut self, ctx: &egui::Context) {
        let area = self.area_canvas;
        let mut lista: Vec<u64> = self.simbolos.recentes.iter().copied().filter(|&r| self.projeto.simbolo(r).is_some()).collect();
        lista.extend(self.projeto.simbolos.iter().map(|s| s.id).filter(|i| !self.simbolos.recentes.contains(i)));
        // dentro de um symbol, ele mesmo não serve
        lista.retain(|&i| self.simbolos.niveis.iter().all(|n| n.simbolo != i));
        lista.truncate(3);
        let (mut colocar, mut novo, mut biblioteca) = (None, false, false);
        let r = egui::Area::new(Id::unique("gaveta_simbolos"))
            .fixed_pos(pos2(area.max.x, area.center().y))
            .pivot(Align2::RIGHT_CENTER)
            .order(egui::Order::Foreground)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::NONE.fill(PAINEL).corner_radius(CornerRadius { nw: 18, sw: 18, ne: 0, se: 0 }).inner_margin(10).stroke(Stroke::new(1.0, PAINEL_CLARO)).show(ui, |ui| {
                    ui.set_width(206.0);
                    ui.spacing_mut().item_spacing = vec2(7.0, 8.0);
                    if lista.is_empty() {
                        ui.add(egui::Label::new(egui::RichText::new(t!("Contorne um desenho com o Laço e toque no botão verde, ou crie um do zero.")).size(13.5).color(TEXTO_FRACO)).selectable(false));
                    } else {
                        ui.horizontal(|ui| {
                            for (n, &id) in lista.iter().enumerate() {
                                let (r, resp) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::click());
                                ui.painter().rect_filled(r, 10, PAPEL);
                                let t = self.mini_do_simbolo(ctx, id, 0);
                                ui.painter().image(t.id(), r.shrink(3.0), UV, Color32::WHITE);
                                self.linhas.lugares.botoes.insert(["gaveta 1", "gaveta 2", "gaveta 3"][n], r.center());
                                if resp.clicked() {
                                    colocar = Some(id);
                                }
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        // desenhando para uma camada Tweening, o symbol novo é o que está aberto
                        let sem_novo = self.desenhando_para_tween();
                        for (icone, nome) in [(Icone::Mais, "Novo"), (Icone::Biblioteca, t!("Biblioteca"))].into_iter().skip(sem_novo as usize) {
                            let l = if nome == "Novo" { 76.0 } else if sem_novo { 206.0 } else { 123.0 };
                            let (r, resp) = ui.allocate_exact_size(vec2(l, 42.0), Sense::click());
                            ui.painter().rect_filled(r, 11, PAINEL_CLARO);
                            icones::desenhar(ui.painter(), icones::area(pos2(r.min.x + 18.0, r.center().y), 18.0), icone, TEXTO);
                            ui.painter().text(pos2(r.min.x + 33.0, r.center().y), Align2::LEFT_CENTER, crate::idioma::tr(&nome), FontId::proportional(14.5), TEXTO);
                            self.linhas.lugares.botoes.insert(if nome == "Novo" { "gaveta novo" } else { "gaveta biblioteca" }, r.center());
                            if resp.clicked() && nome == "Novo" {
                                novo = true;
                            } else if resp.clicked() {
                                biblioteca = true;
                            }
                        }
                    });
                });
            })
            .response
            .rect;
        let fora = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p)));
        if fora || self.tocando || colocar.is_some() || novo || biblioteca {
            self.simbolos.gaveta = false;
        }
        if let Some(id) = colocar {
            self.colocar_simbolo(id);
        } else if novo {
            self.novo_simbolo();
        } else if biblioteca {
            self.abrir_biblioteca();
        }
    }

    // ------------------------------------------------------------ janelas

    pub(super) fn janelas_dos_simbolos(&mut self, ctx: &egui::Context) {
        match self.simbolos.janela.take() {
            None => {}
            Some(Janela::Nome(o_que, texto, focar)) => self.janela_nome(ctx, o_que, texto, focar),
            Some(Janela::Mais) => self.janela_mais(ctx),
        }
    }

    /// Depois do Animar: o nome do symbol, com a sugestão já escrita. Fechar é o mesmo que Pular.
    fn janela_do_animado(&mut self, ctx: &egui::Context, mut texto: String, focar: bool) {
        let sugestao = self.nome_do_aberto();
        let (mut pronto, mut pular) = (false, false);
        let fechar = folha(ctx, "nome_do_animado", true, |ui, largura| {
            let (_, x) = cabecalho(ui, largura, t!("Nome do symbol"), false);
            self.teclado.campo(ui, Id::unique("campo_do_animado"), &mut texto, &sugestao, false, focar);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let l = vec2((largura - 8.0) / 2.0, 48.0);
                let b = |texto: &str, cor, tinta| egui::Button::new(egui::RichText::new(texto.to_owned()).strong().size(16.0).color(tinta)).fill(cor).corner_radius(14).min_size(l);
                let r = ui.add(b(t!("Pular"), PAINEL_CLARO, TEXTO));
                self.linhas.lugares.botoes.insert("pular nome", r.rect.center());
                pular = r.clicked();
                let r = ui.add(b(t!("Pronto"), DESTAQUE, Color32::BLACK));
                self.linhas.lugares.botoes.insert("nome pronto", r.rect.center());
                pronto = r.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
            x
        });
        let nome: String = texto.trim().chars().take(40).collect();
        if pronto && !nome.is_empty() {
            self.animar_com_nome(Some(&nome));
        } else if pronto || pular || fechar {
            self.animar_com_nome(None);
        } else {
            self.simbolos.janela = Some(Janela::Nome(Nomear::Animado, texto, false));
        }
    }

    /// Fica em cima, para o teclado do celular não cobrir.
    fn janela_nome(&mut self, ctx: &egui::Context, o_que: Nomear, mut texto: String, focar: bool) {
        if matches!(o_que, Nomear::Selecao) && self.selecao.is_none() {
            return self.teclado.fechar();
        }
        if matches!(o_que, Nomear::Animado) {
            return self.janela_do_animado(ctx, texto, focar);
        }
        let pasta = matches!(o_que, Nomear::NovaPasta(_) | Nomear::RenomearPasta(_));
        let renomear = matches!(o_que, Nomear::Renomear(_) | Nomear::RenomearPasta(_));
        let sugestao = if pasta { self.pasta_livre() } else { self.projeto.nome_livre("Symbol") };
        let titulo = match o_que {
            Nomear::NovaPasta(_) => t!("Nova pasta"),
            _ if renomear => "Renomear",
            _ => t!("Criar symbol"),
        };
        let (mut feito, mut fechar) = (false, false);
        fechar |= folha(ctx, "simbolo_nome", true, |ui, largura| {
            let (_, x) = cabecalho(ui, largura, titulo, false);
            self.teclado.campo(ui, Id::unique("nome_do_simbolo"), &mut texto, if pasta && renomear { t!("Nome da pasta") } else if renomear { t!("Nome do symbol") } else { &sugestao }, false, focar);
            if !renomear && !pasta {
                let frase = if matches!(o_que, Nomear::Selecao) { t!("O desenho vai para a Biblioteca e continua aqui no lugar.") } else { t!("Os frames vão para dentro do symbol, e a animação continua igual.") };
                ui.label(egui::RichText::new(crate::idioma::tr(&frase)).size(13.5).color(TEXTO_FRACO));
            }
            let b = largo(ui, botao_largo(if renomear { t!("Guardar") } else if pasta { t!("Criar pasta") } else { t!("Criar symbol") }, largura));
            self.linhas.lugares.botoes.insert("criar", b.rect.center());
            feito = b.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
            x
        });
        // sem digitar nada, vale o nome sugerido
        if feito && texto.trim().is_empty() && !renomear {
            texto = sugestao;
        }
        if feito && !texto.trim().is_empty() {
            self.teclado.fechar();
            let nome: String = texto.trim().chars().take(40).collect();
            match o_que {
                Nomear::Selecao => self.virar_simbolo(&nome),
                Nomear::Animado => {} // tem o cartão dele
                Nomear::Frames(c, a, b) => self.virar_simbolo_de_frames(&nome, (c, a, b)),
                Nomear::NovaPasta(simbolo) => {
                    let id = self.historico.tudo(&mut self.projeto, |p| {
                        let id = p.nova_pasta(&nome);
                        if let Some(s) = simbolo {
                            p.mover_para_pasta(s, Some(id));
                        }
                        id
                    });
                    self.mudou_estrutura(self.agora);
                    self.simbolos.biblioteca.abrir_pasta(Some(id));
                }
                Nomear::RenomearPasta(id) => {
                    self.historico.tudo(&mut self.projeto, |p| {
                        if let Some(x) = p.pastas.iter_mut().find(|x| x.id == id) {
                            x.nome = nome;
                        }
                    });
                    self.mudou_estrutura(self.agora);
                }
                Nomear::Renomear(id) => {
                    self.historico.tudo(&mut self.projeto, |p| {
                        if let Some(s) = p.simbolos.iter_mut().find(|s| s.id == id) {
                            s.nome = nome;
                        }
                    });
                    self.mudou_estrutura(self.agora);
                }
            }
        } else if fechar {
            self.teclado.fechar();
        } else {
            self.simbolos.janela = Some(Janela::Nome(o_que, texto, false));
        }
    }

    /// Como a animação de dentro toca: modo, começo e velocidade.
    pub(super) fn animacao_de_dentro(&mut self, ui: &mut Ui, largura: f32, i: &Instancia, novo: &mut Instancia) {
        let n = self.projeto.simbolo(i.simbolo).map_or(1, |s| s.duracao());
        if n < 2 {
            return;
        }
        ui.label(egui::RichText::new(t!("Animação de dentro")).size(14.0).color(TEXTO_FRACO));
        let modos = [ModoSimbolo::Repetir, ModoSimbolo::UmaVez, ModoSimbolo::Parado, ModoSimbolo::Clipe];
        if let Some(k) = segmento(ui, largura, &[t!("Repetir"), t!("Uma vez"), t!("Parado"), t!("Clipe")], modos.iter().position(|m| *m == i.modo).unwrap_or(0)) {
            novo.modo = modos[k];
        }
        let parado = i.modo == ModoSimbolo::Parado;
        // o começo pode ter passado do fim (cópias e Inbetween somam frames)
        let ini = Instancia { ja: 0, ..i.clone() }.quadro(n, 0);
        if let Some(d) = menos_mais(ui, largura, if parado { t!("Mostrar o frame") } else { t!("Começar no frame") }, &tf!("{} de {n}", ini + 1, n = n), true, true) {
            novo.ini = (ini as i32 + d).rem_euclid(n as i32);
        }
        let clipe = i.modo == ModoSimbolo::Clipe;
        if !parado {
            super::menu::linha_alternar(ui, largura, t!("Tocar ao contrário"), &mut novo.volta);
        }
        if clipe {
            super::menu::linha_alternar(ui, largura, t!("Parar no fim"), &mut novo.parar);
            // ao contrário, o fim é o primeiro frame: começando nele, nada tocaria
            if novo.parar && (novo.parar, novo.volta) != (i.parar, i.volta) {
                novo.ini = match (novo.volta, ini) {
                    (true, 0) => n as i32 - 1,
                    (false, q) if q == n - 1 => 0,
                    _ => novo.ini,
                };
            }
            ui.add(egui::Label::new(egui::RichText::new(t!("Toca sempre, mesmo com o symbol de fora parado.")).size(13.0).color(TEXTO_FRACO)).selectable(false));
            let atual = VELOCIDADES.iter().position(|v| v.0 == i.vel).unwrap_or(1);
            if let Some(k) = segmento(ui, largura, &VELOCIDADES.map(|v| v.1), atual) {
                novo.vel = VELOCIDADES[k].0;
            }
        }
    }

    /// `true` = o dedo soltou.
    pub(super) fn linha_da_opacidade(ui: &mut Ui, largura: f32, i: &Instancia, novo: &mut Instancia, menor: f64) -> bool {
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = (largura - 170.0).max(80.0);
            ui.label(t!("Opacidade"));
            let mut v = i.opacidade * 100.0;
            let r = ui.add(egui::Slider::new(&mut v, menor * 100.0..=100.0).custom_formatter(|v, _| format!("{v:.0}%")).show_value(true));
            if r.changed() {
                novo.opacidade = (v / 100.0).clamp(menor, 1.0);
            }
            r.drag_stopped() || (r.changed() && !r.dragged())
        })
        .inner
    }

    fn janela_mais(&mut self, ctx: &egui::Context) {
        if self.tween_escolhida() {
            return self.janela_mais_do_tween(ctx);
        }
        let Some((_, _, i)) = self.simbolo_escolhido() else { return };
        let Some(nome) = self.projeto.simbolo(i.simbolo).map(|s| s.nome.clone()) else { return };
        let (mut novo, mut tocou) = (i.clone(), None);
        let leva = self.quem_leva_o_escolhido();
        let mut soltou = false;
        let fechar = folha(ctx, "simbolo_mais", false, |ui, largura| {
            let (_, x) = cabecalho(ui, largura, &nome, false);
            self.animacao_de_dentro(ui, largura, &i, &mut novo);
            let rotulo = match &leva {
                Some(n) => tf!("Soltar de {n}", n = n),
                None => t!("Prender em outro symbol").into(),
            };
            let b = egui::Button::new(egui::RichText::new(crate::idioma::tr(&rotulo)).size(15.0)).min_size(vec2(largura, 44.0)).corner_radius(12).fill(PAINEL_CLARO);
            let r = largo(ui, b);
            self.linhas.lugares.botoes.insert(if leva.is_some() { "Soltar" } else { "Prender" }, r.rect.center());
            if r.clicked() {
                tocou = Some(if leva.is_some() { "Soltar" } else { "Prender" });
            }
            soltou = Self::linha_da_opacidade(ui, largura, &i, &mut novo, 0.05);
            ui.add_space(2.0);
            for grupo in [&["Trocar symbol", "Tamanho original"][..], &["Espelhar", "Separar em desenho"], &["Copiar", "Duplicar", "Apagar"]] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let l = (largura - 8.0 * (grupo.len() as f32 - 1.0)) / grupo.len() as f32;
                    for &t in grupo {
                        let cor = if t == "Apagar" { VERMELHO } else { TEXTO };
                        let r = ui.add(egui::Button::new(egui::RichText::new(crate::idioma::tr(&t)).size(15.0).color(cor)).min_size(vec2(l, 44.0)).corner_radius(12).fill(PAINEL_CLARO));
                        self.linhas.lugares.botoes.insert(t, r.rect.center());
                        if r.clicked() {
                            tocou = Some(t);
                        }
                    }
                });
            }
            x
        });
        let so_opacidade = novo == Instancia { opacidade: novo.opacidade, ..i.clone() };
        if novo != i {
            self.mudar_simbolo(|i| *i = novo);
        }
        if soltou || !so_opacidade || fechar {
            self.firmar_simbolo();
        }
        if !fechar && tocou.is_none() {
            self.simbolos.janela = Some(Janela::Mais);
        }
        match tocou {
            Some("Prender") => self.comecar_a_prender(),
            Some("Soltar") => self.soltar_de_quem_leva(),
            Some("Trocar symbol") => self.abrir_troca(),
            Some("Tamanho original") => self.mudar_e_firmar(|i| i.restaurar()),
            Some("Espelhar") => self.mudar_e_firmar(|i| i.sx = -i.sx),
            Some("Separar em desenho") => self.simbolo_em_desenho(),
            Some("Copiar") => {
                self.copiar_selecao();
            }
            Some("Duplicar") => {
                self.colocar_instancia(Instancia { p: [i.p[0] + 24.0, i.p[1] + 24.0], ..i });
            }
            Some("Apagar") => self.apagar_escolhido(),
            _ => {}
        }
    }

    fn apagar_escolhido(&mut self) {
        let Some((cel, k, _)) = self.simbolo_escolhido() else { return };
        self.soltar_simbolo();
        let c = self.camada;
        self.estrutura(self.agora, |p| {
            p.mexer_simbolos(c, cel, |v| {
                v.remove(k);
            });
        });
    }

    // ------------------------------------------------------------ miniaturas

    /// Tudo o que a camada mostra no frame, em miniatura. `r` tem a proporção do canvas.
    pub(super) fn pintar_frame(&mut self, ctx: &egui::Context, p: &egui::Painter, camada: usize, frame: u32, r: Rect, tinta: Color32) {
        let Some((cel, t)) = self.projeto.celula_viva(camada, frame) else { return };
        if cel.simbolos.is_empty() {
            let d = cel.imagem();
            drop(cel);
            if let Some(d) = d {
                self.pintar_miniatura(ctx, p, d, r, tinta);
            }
            return;
        }
        let cel = cel.into_owned();
        if let Some(d) = cel.imagem() {
            self.pintar_miniatura(ctx, p, d, r, tinta);
        }
        {
            let cel = &cel;
            let k = (0, chave(&self.projeto, cel, t), 0);
            let tex = match self.simbolos.minis.get(&k) {
                Some(t) => t.clone(),
                None => {
                    let (w, h) = (144u32, (144 * self.projeto.altura / self.projeto.largura.max(1)).max(1));
                    let mut px = vec![0u8; (w * h * 4) as usize];
                    simbolos_na_miniatura(&self.projeto, &self.simbolos.cache, cel, t, &mut px, w, h);
                    self.guardar_mini(ctx, k, [w as usize, h as usize], &px)
                }
            };
            p.with_clip_rect(p.clip_rect().intersect(r)).image(tex.id(), r, UV, tinta);
        }
    }

    fn guardar_mini(&mut self, ctx: &egui::Context, k: (u8, u64, u64), tamanho: [usize; 2], px: &[u8]) -> TextureHandle {
        if self.simbolos.minis.len() > 500 {
            self.simbolos.minis.clear();
        }
        let t = ctx.load_texture("mini_simbolo", ColorImage::from_rgba_unmultiplied(tamanho, px), TextureOptions::LINEAR);
        self.simbolos.minis.insert(k, t.clone());
        t
    }

    /// Miniatura quadrada de um frame do symbol.
    pub(super) fn mini_do_simbolo(&mut self, ctx: &egui::Context, id: u64, quadro: u32) -> TextureHandle {
        let k = (1, id, quadro as u64);
        if let Some(t) = self.simbolos.minis.get(&k) {
            return t.clone();
        }
        let px = clipbook_render::miniatura_do_simbolo(&self.projeto, &self.simbolos.cache, id, quadro, 160);
        self.guardar_mini(ctx, k, [160, 160], &px)
    }

    /// Selo azul: este frame tem um symbol.
    pub(super) fn selo_de_simbolo(p: &egui::Painter, canto: Pos2) {
        let r = Rect::from_min_max(canto - vec2(13.0, 0.0), canto + vec2(0.0, 13.0));
        p.rect_filled(r, 4, AZUL);
        icones::desenhar(p, r.shrink(2.0), Icone::Symbols, Color32::WHITE);
    }

    /// Roteiro: o cartão Mais do escolhido.
    pub(super) fn abrir_mais_teste(&mut self) {
        self.simbolos.janela = Some(Janela::Mais);
    }

    /// Roteiro de teste: o que está escolhido e o que há na Biblioteca.
    pub fn ver_simbolos_teste(&self) -> String {
        let e = self.simbolo_escolhido().map(|(_, k, i)| format!("{k} p=[{:.0}, {:.0}] giro={:.0} tam={:.2} formato={} op={:.2} {:?}{}", i.p[0], i.p[1], i.rot, i.sx, i.formato.as_ref().map_or(0, |f| f.pontos().len()), i.opacidade, i.modo, i.ini));
        let b: Vec<String> = self.projeto.simbolos.iter().map(|s| format!("{}({})", s.nome, s.duracao())).collect();
        format!("escolhido: {} | biblioteca: {} | nível {}", e.unwrap_or("nenhum".into()), b.join(", "), self.simbolos.niveis.len())
    }
}

pub(super) const UV: Rect = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));

fn no_f32(q: [f64; 2]) -> [f32; 2] {
    [q[0] as f32, q[1] as f32]
}

/// Ângulo em (-180, 180].
fn normal(a: f64) -> f64 {
    let a = a.rem_euclid(360.0);
    if a > 180.0 { a - 360.0 } else { a }
}

fn dentro_do_poligono(v: &[[f64; 2]], q: [f64; 2]) -> bool {
    let mut dentro = false;
    for k in 0..v.len() {
        let (a, b) = (v[k], v[(k + 1) % v.len()]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            dentro = !dentro;
        }
    }
    dentro
}

/// Folha com fundo escurecido. `true` = pediu para fechar.
pub(super) fn folha(ctx: &egui::Context, id: &str, em_cima: bool, conteudo: impl FnOnce(&mut Ui, f32) -> bool) -> bool {
    let tela = ctx.content_rect();
    let largura = (tela.width() - 24.0).min(440.0);
    let fundo = egui::Area::new(Id::unique((id.to_owned(), "fundo"))).fixed_pos(tela.min).order(egui::Order::Middle).fade_in(false).show(ctx, |ui| {
        let (r, resp) = ui.allocate_exact_size(tela.size(), Sense::click());
        ui.painter().rect_filled(r, 0, Color32::from_black_alpha(90));
        resp
    });
    let (lado, y) = if em_cima { (Align2::CENTER_TOP, 64.0) } else { (Align2::CENTER_BOTTOM, 0.0) };
    let cantos = if em_cima { CornerRadius::same(20) } else { CornerRadius { nw: 20, ne: 20, sw: 0, se: 0 } };
    let fechou = egui::Area::new(Id::unique(id.to_owned()))
        .anchor(lado, vec2(0.0, y))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(PAINEL)
                .corner_radius(cantos)
                .inner_margin(egui::Margin { left: 12, right: 12, top: 8, bottom: 14 })
                .show(ui, |ui| {
                    ui.set_width(largura);
                    conteudo(ui, largura)
                })
                .inner
        })
        .inner;
    fechou || fundo.inner.clicked()
}

pub(super) fn botao_largo(texto: &str, largura: f32) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(texto.to_owned()).strong().size(16.0).color(Color32::BLACK)).fill(DESTAQUE).corner_radius(14).min_size(vec2(largura, 48.0))
}

/// Botão da largura da folha, com o texto no meio.
pub(super) fn largo(ui: &mut Ui, b: egui::Button) -> egui::Response {
    ui.vertical_centered(|ui| ui.add(b)).inner
}

/// Opções lado a lado. Devolve a tocada, se for outra.
pub(super) fn segmento(ui: &mut Ui, largura: f32, nomes: &[&'static str], atual: usize) -> Option<usize> {
    segmento_escrito(ui, largura, &nomes.iter().map(|n| (*n, crate::idioma::tr(n).to_string())).collect::<Vec<_>>(), atual)
}

/// O mesmo, com o texto já pronto: (nome do lugar, texto).
pub(super) fn segmento_escrito(ui: &mut Ui, largura: f32, nomes: &[(&'static str, String)], atual: usize) -> Option<usize> {
    let mut tocou = None;
    let (r, _) = ui.allocate_exact_size(vec2(largura, 40.0), Sense::hover());
    ui.painter().rect_filled(r, 12, FUNDO);
    let l = largura / nomes.len() as f32;
    for (k, (nome, texto)) in nomes.iter().enumerate() {
        let q = Rect::from_min_size(pos2(r.min.x + l * k as f32, r.min.y), vec2(l, 40.0)).shrink(3.0);
        let resp = ui.interact(q, ui.scope_id().with(("segmento", *nome)), Sense::click());
        super::menu::marcar_lugar(ui, nome, q.center());
        if k == atual {
            ui.painter().rect_filled(q, 10, DESTAQUE);
        }
        ui.painter().text(q.center(), Align2::CENTER_CENTER, texto, FontId::proportional(14.0), if k == atual { Color32::BLACK } else { TEXTO });
        if resp.clicked() && k != atual {
            tocou = Some(k);
        }
    }
    tocou
}

/// "Texto   [−] valor [+]". Devolve −1 ou +1.
pub(super) fn menos_mais(ui: &mut Ui, largura: f32, texto: &str, valor: &str, pode_menos: bool, pode_mais: bool) -> Option<i32> {
    let mut d = None;
    let (r, _) = ui.allocate_exact_size(vec2(largura, 42.0), Sense::hover());
    let p = ui.painter().clone();
    p.text(pos2(r.min.x + 4.0, r.center().y), Align2::LEFT_CENTER, crate::idioma::tr(&texto), FontId::proportional(15.5), TEXTO);
    let mais = Rect::from_center_size(pos2(r.max.x - 21.0, r.center().y), vec2(42.0, 38.0));
    let menos = mais.translate(vec2(-112.0, 0.0));
    p.text((mais.center() + menos.center().to_vec2()) / 2.0, Align2::CENTER_CENTER, valor, FontId::proportional(15.5), TEXTO);
    for (q, sinal, pode, v) in [(menos, "−", pode_menos, -1), (mais, "+", pode_mais, 1)] {
        let resp = ui.interact(q, ui.scope_id().with((texto, sinal)), if pode { Sense::click() } else { Sense::hover() });
        p.rect_filled(q, 10, if pode { PAINEL_CLARO } else { PAINEL_CLARO.gamma_multiply(0.5) });
        p.text(q.center(), Align2::CENTER_CENTER, sinal, FontId::proportional(19.0), if pode { TEXTO } else { DESATIVADO });
        if resp.clicked() {
            d = Some(v);
        }
    }
    d
}

#[cfg(test)]
mod testes {
    use super::*;
    use clipbook_nucleo::{Celula, Projeto};
    use clipbook_render::{compor, Cena};

    /// Um quadrado preto de 20×12 em (10, 8), e o laço em volta dele.
    fn editor(nome: &str) -> Editor {
        let dir = std::env::temp_dir().join(format!("clipbook_sim_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pasta = dir.join("projetos").join("t");
        std::fs::create_dir_all(&pasta).unwrap();
        let mut p = Projeto::novo("t", 80, 60, 12); p.garantir_background();
        let d = quadrado(&p, 10, 8, [0, 0, 0, 255]);
        let id = p.adicionar_desenho(d);
        p.camadas[1].celulas = vec![Celula::com(id, 1), Celula::vazia(3)];
        Editor::new(p, pasta)
    }

    fn quadrado(p: &Projeto, x0: i32, y0: i32, cor: [u8; 4]) -> Desenho {
        let mut d = p.desenho_vazio();
        for y in y0..y0 + 12 {
            for x in x0..x0 + 20 {
                d.por(x, y, cor);
            }
        }
        d
    }

    fn pintar(ed: &mut Editor, x0: i32, cor: [u8; 4]) {
        let (c, f) = (ed.camada, ed.frame);
        ed.historico.abrir_grupo();
        let (_, id) = ed.historico.estrutura(&mut ed.projeto, |p| p.preparar_para_desenhar(c, f));
        let novo = quadrado(&ed.projeto, x0, 30, cor);
        let d = ed.projeto.desenhos.get_mut(&id).unwrap();
        let antes = d.clone();
        novo.trechos(&novo.ret_total(), |x0, y, px| (x0..).zip(px.chunks_exact(4)).filter(|(_, q)| q[3] > 0).for_each(|(x, q)| d.por(x, y, q.try_into().unwrap())));
        ed.historico.pixels(id, &antes, d);
        ed.historico.fechar_grupo();
    }

    fn tela(ed: &Editor, f: u32) -> Vec<u8> {
        compor(&Cena::simples(&ed.projeto, f))
    }

    fn virar(ed: &mut Editor, nome: &str) {
        ed.ferramenta = Ferramenta::Laco;
        assert_eq!(ed.selecionar_tudo(), None);
        ed.virar_simbolo(nome);
    }

    #[test]
    fn virar_symbol_nao_muda_a_tela_e_um_desfazer_volta() {
        let mut ed = editor("virar");
        let (antes, camadas) = (tela(&ed, 0), ed.projeto.camadas.clone());
        virar(&mut ed, "Robô");
        assert_eq!(tela(&ed, 0), antes);
        let (_, _, i) = ed.simbolo_escolhido().unwrap();
        assert_eq!((i.p, i.c), ([20.0, 14.0], [20.0, 14.0]), "o pivô nasce no centro");
        assert!(ed.projeto.camadas[1].celulas[0].desenho.is_none());
        ed.desfazer(0.0);
        assert!(ed.projeto.simbolos.is_empty() && !ed.historico.pode_desfazer());
        assert_eq!((tela(&ed, 0), &ed.projeto.camadas), (antes.clone(), &camadas));
        ed.refazer(0.0);
        assert_eq!((tela(&ed, 0), ed.projeto.simbolos.len()), (antes, 1));
    }

    /// 1.0, relatório 4.1: + → Tweening nasce vazia, desenha no lugar, Animar põe ali.
    #[test]
    fn tweening_nasce_vazia_desenha_e_anima() {
        let mut ed = editor("tw_vazia");
        ed.layout = crate::configuracoes::Layout::Avancado;
        ed.camada = 1;
        let antes = tela(&ed, 0);
        ed.pedir_tweening();
        assert!(ed.desenhando_para_tween(), "já abre para desenhar");
        ed.sair_do_simbolo();
        let c = ed.camada;
        assert!(ed.projeto.camadas[c].tween.as_ref().unwrap().vazia() && ed.projeto.simbolos.is_empty(), "sem desenho, nada muda");
        ed.desenhar_no_tween();
        pintar(&mut ed, 40, [255, 0, 0, 255]);
        ed.sair_do_simbolo();
        let i = ed.projeto.tween_em(c, 0.0).unwrap();
        assert_eq!(i.p, [50.0, 36.0], "no lugar em que foi desenhado");
        assert_eq!(ed.projeto.simbolo(i.simbolo).unwrap().nome, ed.projeto.camadas[c].nome);
        let depois = tela(&ed, 0);
        let px = |t: &[u8], x: usize, y: usize| t[(y * 80 + x) * 4..][..4].to_vec();
        assert_eq!((px(&depois, 45, 35), px(&depois, 15, 10)), (vec![255, 0, 0, 255], px(&antes, 15, 10)));
        // um desfazer tira o desenho e o symbol; a camada fica vazia
        ed.desfazer(0.0);
        assert!(ed.projeto.tween_em(c, 0.0).is_none() && ed.projeto.simbolos.is_empty());
        // Usar symbol: o escolhido entra no ponto vazio
        ed.escolher_camada(1);
        virar(&mut ed, "Robô");
        let robo = ed.projeto.simbolos[0].id;
        ed.escolher_camada(c);
        ed.criar_tweening(robo);
        assert_eq!(ed.projeto.tween_em(c, 0.0).map(|i| i.simbolo), Some(robo));
    }

    /// "Virar Tweening", no Laço: o pedaço ganha uma camada Tweening, e a tela fica igual.
    #[test]
    fn virar_tweening_no_laco() {
        let mut ed = editor("virar_tw");
        ed.layout = crate::configuracoes::Layout::Avancado;
        let antes = tela(&ed, 0);
        ed.ferramenta = Ferramenta::Laco;
        assert_eq!(ed.selecionar_tudo(), None);
        ed.virar_tweening();
        assert!(ed.projeto.camadas[ed.camada].tweening() && ed.camada == 2);
        assert_eq!(tela(&ed, 0), antes);
        ed.desfazer(0.0);
        assert!(ed.projeto.camadas.len() == 2 && ed.projeto.simbolos.is_empty());
    }

    #[test]
    fn frames_vinculados_nao_perdem_o_desenho() {
        let mut ed = editor("vinculo");
        ed.projeto.vincular_em_todas(0);
        let antes: Vec<_> = (0..3).map(|f| tela(&ed, f)).collect();
        virar(&mut ed, "Robô");
        assert_eq!((0..3).map(|f| tela(&ed, f)).collect::<Vec<_>>(), antes);
    }

    #[test]
    fn mexer_e_um_passo_e_vale_para_o_loop() {
        let mut ed = editor("mexer");
        virar(&mut ed, "Robô");
        for x in [25.0, 30.0, 40.0] {
            ed.mudar_simbolo(|i| i.p[0] = x);
        }
        ed.firmar_simbolo();
        assert_eq!(ed.simbolo_escolhido().unwrap().2.p[0], 40.0);
        ed.desfazer(0.0);
        assert_eq!(ed.projeto.camadas[1].celulas[0].simbolos[0].p[0], 20.0, "o arrasto inteiro é um passo");
        // toque: escolhe pelo que está desenhado
        assert_eq!(ed.simbolo_no_ponto([20.0, 14.0], 2.0), Some((1, 0)));
        assert_eq!(ed.simbolo_no_ponto([60.0, 50.0], 2.0), None);
    }

    #[test]
    fn editar_por_dentro_muda_todas_e_vira_um_passo() {
        let mut ed = editor("dentro");
        virar(&mut ed, "Robô");
        let i = ed.simbolo_escolhido().unwrap().2;
        ed.colocar_instancia(Instancia { p: [60.0, 14.0], ..i });
        let antes = tela(&ed, 0);
        ed.abrir_escolhido();
        assert!(ed.dentro_de_simbolo() && ed.projeto.camadas.len() == 1 && ed.projeto.audios.is_empty());
        assert!(ed.fundo_do_simbolo(false).is_some());
        ed.ferramenta = Ferramenta::Pincel;
        ed.estrutura(0.0, |p| p.camadas[0].celulas.push(Celula::vazia(1)));
        pintar(&mut ed, 10, [200, 0, 0, 255]);
        pintar(&mut ed, 14, [0, 200, 0, 255]);
        // salvar no meio guarda a cena inteira
        ed.estrutura_suja = true;
        ed.salvar();
        let (disco, avisos) = clipbook_arquivo::carregar_pasta(&ed.dir).unwrap();
        assert!(avisos.is_empty() && disco.camadas[1].celulas[0].simbolos.len() == 2 && disco.simbolos[0].duracao() == 2);
        assert!(ed.dentro_de_simbolo());
        assert!(ed.sair_do_simbolo() && !ed.dentro_de_simbolo());
        let depois = tela(&ed, 0);
        assert_eq!(compor(&Cena::simples(&disco, 0)), depois, "o disco e a tela são iguais");
        let px = |x: usize, y: usize| depois[(y * 80 + x) * 4..][..3].to_vec();
        assert_eq!((px(12, 35), px(52, 35)), (vec![200, 0, 0], vec![200, 0, 0]), "as duas mudaram");
        ed.desfazer(0.0);
        assert_eq!(tela(&ed, 0), antes, "a visita inteira é um passo");
        assert_eq!(ed.projeto.simbolos[0].duracao(), 1);
        ed.refazer(0.0);
        assert_eq!(tela(&ed, 0), depois);
    }

    /// A tela do editor agora, com e sem o onion.
    fn onion_muda(ed: &Editor) -> usize {
        let r = ed.projeto.canvas();
        let o = clipbook_render::OpcoesOnion::default();
        let (com, sem) = (ed.compor(&r, Some(o)), ed.compor(&r, None));
        com.chunks_exact(4).zip(sem.chunks_exact(4)).filter(|(a, b)| a != b).count()
    }

    /// 1.0: o onion na tela de editar o symbol. Com vários frames, os dele; com um só, os da cena.
    #[test]
    fn onion_dentro_do_symbol() {
        let mut ed = editor("onion_dentro");
        // a cena: o quadrado no frame 1, e outro desenho, mais à direita, no frame 2
        ed.projeto.camadas[1].celulas.truncate(1);
        ed.projeto.camadas[1].celulas.push(Celula::vazia(1));
        ed.ir_para(1);
        pintar(&mut ed, 50, [0, 0, 0, 255]);
        ed.ir_para(0);
        virar(&mut ed, "Robô");
        ed.abrir_escolhido();
        ed.onion.ativo = false;
        ed.atualizar_onion_de_fora();
        assert_eq!(onion_muda(&ed), 0, "desligado, nada aparece");
        ed.onion.ativo = true;
        ed.atualizar_onion_de_fora();
        assert_eq!(onion_muda(&ed), 240, "o desenho do frame 2 da cena, no lugar dele");
        let px = ed.compor(&ed.projeto.canvas(), Some(ed.onion));
        let q = &px[(35 * 80 + 55) * 4..][..3];
        assert!(q[0] != q[1] || q[1] != q[2], "tingido: {q:?}");
        // com mais frames, os do symbol tomam o lugar
        ed.estrutura(0.0, |p| p.camadas[0].celulas.push(Celula::vazia(1)));
        ed.ir_para(1);
        ed.atualizar_onion_de_fora();
        assert_eq!(onion_muda(&ed), 240);
        let px = ed.compor(&ed.projeto.canvas(), Some(ed.onion));
        let q = &px[(14 * 80 + 15) * 4..][..3];
        assert!(q[0] != q[1] || q[1] != q[2], "o frame 1 do symbol, tingido: {q:?}");
        // sair não deixa nada para trás
        ed.sair_do_simbolo();
        assert!(ed.fundo_do_simbolo(true).is_none());
    }

    /// Numa Tweening, o onion de dentro mostra o symbol onde ele está nos frames vizinhos.
    #[test]
    fn onion_dentro_da_tweening() {
        let mut ed = editor("onion_tw");
        ed.layout = crate::configuracoes::Layout::Avancado;
        ed.ir_para(0);
        ed.ferramenta = Ferramenta::Laco;
        assert_eq!(ed.selecionar_tudo(), None);
        ed.virar_tweening();
        ed.ir_para(2);
        ed.mudar_simbolo(|i| i.p[0] += 40.0);
        ed.firmar_simbolo();
        ed.ir_para(1);
        ed.abrir_escolhido();
        assert!(ed.dentro_de_simbolo());
        ed.onion.ativo = true;
        ed.atualizar_onion_de_fora();
        assert!(onion_muda(&ed) > 200, "{}", onion_muda(&ed));
    }

    /// Bug da 1.0: "Criar symbol" enquanto se desenha para a Tweening fazia dois symbols.
    #[test]
    fn criar_symbol_na_tweening_faz_um_so() {
        let mut ed = editor("um_so");
        ed.layout = crate::configuracoes::Layout::Avancado;
        ed.camada = 1;
        ed.pedir_tweening();
        let c = ed.simbolos.niveis[0].camada;
        pintar(&mut ed, 40, [255, 0, 0, 255]);
        ed.ferramenta = Ferramenta::Laco;
        assert_eq!(ed.selecionar_tudo(), None);
        ed.pedir_nome_da_selecao();
        let Some(Janela::Nome(Nomear::Animado, sugestao, _)) = &ed.simbolos.janela else { panic!("abre o cartão deste symbol") };
        assert_eq!(sugestao, "Tweening 1");
        ed.animar_com_nome(Some("Robô"));
        assert!(!ed.dentro_de_simbolo() && ed.simbolos.janela.is_none());
        assert_eq!(ed.projeto.simbolos.iter().map(|s| s.nome.as_str()).collect::<Vec<_>>(), ["Robô"], "um symbol só");
        assert_eq!(ed.projeto.camadas[c].nome, "Robô", "a camada tinha o nome automático");
        let i = ed.projeto.tween_em(c, 0.0).unwrap();
        assert_eq!((i.simbolo, i.p), (ed.projeto.simbolos[0].id, [50.0, 36.0]));
        assert_eq!(tela(&ed, 0)[(35 * 80 + 45) * 4..][..4], [255, 0, 0, 255]);
        // o nome e o Animar são um passo só
        ed.desfazer(0.0);
        assert!(ed.projeto.simbolos.is_empty() && ed.projeto.tween_em(c, 0.0).is_none());
        assert_eq!(ed.projeto.camadas[c].nome, "Tweening 1");
        ed.refazer(0.0);
        assert_eq!((ed.projeto.simbolos[0].nome.as_str(), ed.projeto.camadas[c].nome.as_str()), ("Robô", "Robô"));
    }

    /// O voltar do celular sai da Biblioteca mesmo com um symbol escolhido, que ela sempre tem.
    #[test]
    fn voltar_fecha_a_biblioteca() {
        let mut ed = editor("voltar_biblioteca");
        let ctx = egui::Context::default();
        ed.menu_aberto = true;
        ed.menu_pagina = super::super::menu::Pagina::Biblioteca;
        ed.simbolos.biblioteca.direto = true;
        ed.simbolos.biblioteca.mostrar(1, None);
        ed.abrir_trazer(&ctx, None);
        assert!(ed.voltar_um_passo(&ctx));
        assert!(ed.simbolos.trazer.is_none() && ed.menu_aberto, "primeiro a janela de cima");
        assert!(ed.voltar_um_passo(&ctx));
        assert!(!ed.menu_aberto, "um toque fecha");
    }

    /// O caminho do lip sync: dentro do "rosto", a boca vira Clipe, e na cena ela toca com o rosto
    /// parado. O arquivo guarda, e o nome antigo dele continua valendo.
    #[test]
    fn a_boca_toca_com_o_rosto_parado() {
        let mut ed = editor("clipe");
        virar(&mut ed, "boca");
        let boca = ed.projeto.simbolos[0].id;
        let d = quadrado(&ed.projeto, 40, 30, [255, 0, 0, 255]);
        let d = ed.projeto.adicionar_desenho(d);
        ed.projeto.simbolos[0].camadas[0].celulas.push(Celula::com(d, 1));
        ed.projeto.camadas[1].celulas = vec![Celula::vazia(4)];
        let vazio = ed.projeto.camada_de_um_frame(Celula::vazia(1));
        let rosto = ed.projeto.adicionar_simbolo("rosto", vazio);
        ed.mudou_estrutura(0.0);
        ed.soltar_simbolo();
        ed.camada = 1;
        assert!(ed.colocar_instancia(Instancia { modo: ModoSimbolo::Parado, ..Instancia::nova(rosto, [40.0, 30.0]) }));
        ed.projeto.camadas[1].celulas[0].exposicao = 4;
        ed.abrir_escolhido();
        assert!(ed.dentro_de_simbolo());
        assert!(ed.colocar_instancia(Instancia::nova(boca, [40.0, 30.0])));
        assert_eq!(ed.simbolo_escolhido().unwrap().2.modo, ModoSimbolo::Repetir, "não nasce como Clipe");
        ed.sair_do_simbolo();
        assert_eq!(tela(&ed, 0), tela(&ed, 1), "em Repetir, segue o rosto");
        ed.camada = 1;
        ed.escolher_simbolo(0);
        ed.abrir_escolhido();
        ed.escolher_simbolo(0);
        ed.mudar_simbolo(|i| (i.modo, i.parar) = (ModoSimbolo::Clipe, true));
        ed.sair_do_simbolo();
        let v: Vec<_> = (0..4).map(|f| tela(&ed, f)).collect();
        assert!(v[0] != v[1] && v[1] == v[2] && v[2] == v[3], "abre e fica aberta");
        assert_eq!(ed.salvar(), None);
        let (p, avisos) = clipbook_arquivo::carregar_pasta(&ed.dir).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        assert_eq!((0..4).map(|f| compor(&Cena::simples(&p, f))).collect::<Vec<_>>(), v);
        assert_eq!(serde_json::to_string(&ModoSimbolo::Clipe).unwrap(), "\"sozinho\"");
    }

    /// Animar (e o Voltar) pedem o nome; Pular fica com a sugestão.
    #[test]
    fn animar_pede_o_nome() {
        let mut ed = editor("animar_nome");
        ed.layout = crate::configuracoes::Layout::Avancado;
        ed.camada = 1;
        ed.pedir_tweening();
        let c = ed.simbolos.niveis[0].camada;
        pintar(&mut ed, 40, [255, 0, 0, 255]);
        assert!(ed.terminar_simbolo() && ed.dentro_de_simbolo(), "ainda espera o nome");
        // o Voltar do celular é o Pular
        assert!(ed.voltar_um_passo(&egui::Context::default()));
        assert!(!ed.dentro_de_simbolo());
        assert_eq!((ed.projeto.simbolos.len(), ed.projeto.simbolos[0].nome.as_str(), ed.projeto.camadas[c].nome.as_str()), (1, "Tweening 1", "Tweening 1"));
        // camada com nome próprio não muda
        ed.projeto.camadas[c].nome = "Braço".into();
        ed.desfazer(0.0);
        ed.projeto.camadas[c].nome = "Braço".into();
        ed.escolher_camada(c);
        ed.desenhar_no_tween();
        pintar(&mut ed, 40, [255, 0, 0, 255]);
        ed.terminar_simbolo();
        ed.animar_com_nome(Some("Mão"));
        assert_eq!((ed.projeto.simbolos[0].nome.as_str(), ed.projeto.camadas[c].nome.as_str()), ("Mão", "Braço"));
        // vazio: sai direto, sem perguntar
        ed.camada = 1;
        ed.pedir_tweening();
        assert!(ed.terminar_simbolo() && !ed.dentro_de_simbolo() && ed.simbolos.janela.is_none());
    }

    #[test]
    fn dentro_de_si_mesmo_nao_pode() {
        let mut ed = editor("ciclo");
        virar(&mut ed, "A");
        let antes = tela(&ed, 0);
        let a = ed.projeto.simbolos[0].id;
        ed.abrir_escolhido();
        ed.colocar_simbolo(a);
        assert_eq!(ed.aviso_pendente.take().as_deref(), Some("Um symbol não pode ficar dentro dele mesmo."));
        // um symbol dentro do outro: dois níveis abertos, e a tela continua igual ao sair
        virar(&mut ed, "B");
        ed.abrir_escolhido();
        assert_eq!(ed.simbolos.niveis.len(), 2);
        ed.colocar_simbolo(a);
        assert!(ed.aviso_pendente.take().is_some());
        pintar(&mut ed, 10, [9, 9, 9, 255]);
        ed.sair_do_simbolo();
        ed.sair_do_simbolo();
        assert_eq!(tela(&ed, 0)[(35 * 80 + 12) * 4], 9);
        ed.desfazer(0.0);
        assert_eq!(ed.projeto.simbolos.len(), 1, "B some junto");
        assert_eq!(tela(&ed, 0), antes);
        // frames copiados com o symbol também não entram nele
        ed.layout = crate::configuracoes::Layout::Avancado;
        ed.acao_bloco(1, 0, "copiar");
        ed.abrir_da_biblioteca(a);
        ed.aviso_pendente = None;
        ed.acao_bloco(0, 0, "colar");
        assert!(ed.aviso_pendente.take().is_some());
        assert!(ed.projeto.camadas[0].celulas[0].simbolos.is_empty(), "dentro do symbol não há Background");
    }

    #[test]
    fn novo_vazio_nao_fica_e_com_desenho_fica() {
        let mut ed = editor("novo");
        ed.novo_simbolo();
        ed.sair_do_simbolo();
        assert!(ed.projeto.simbolos.is_empty() && !ed.historico.pode_desfazer());
        ed.novo_simbolo();
        pintar(&mut ed, 10, [1, 2, 3, 255]);
        ed.sair_do_simbolo();
        assert_eq!(ed.projeto.simbolos.len(), 1);
        ed.desfazer(0.0);
        assert!(ed.projeto.simbolos.is_empty(), "um desfazer tira");
    }

    #[test]
    fn apagar_da_biblioteca_virando_desenho() {
        let mut ed = editor("apagar");
        virar(&mut ed, "Robô");
        let antes = tela(&ed, 0);
        let id = ed.projeto.simbolos[0].id;
        ed.apagar_varios_da_biblioteca(&[id], true);
        assert!(ed.projeto.simbolos.is_empty() && ed.projeto.camadas[1].celulas[0].simbolos.is_empty());
        assert_eq!(tela(&ed, 0), antes, "nada some");
        ed.desfazer(0.0);
        assert_eq!((ed.projeto.simbolos.len(), tela(&ed, 0)), (1, antes));
        ed.apagar_varios_da_biblioteca(&[id], false);
        assert!(!ed.projeto.camadas[1].celulas[0].tem_conteudo());
    }

    #[test]
    fn inbetween_gira_e_desfaz() {
        let mut ed = editor("inb");
        ed.layout = crate::configuracoes::Layout::Avancado;
        virar(&mut ed, "Robô");
        let i = ed.simbolo_escolhido().unwrap().2;
        ed.ir_para(3);
        ed.colocar_instancia(Instancia { p: [50.0, 40.0], rot: 90.0, sx: 2.0, sy: 2.0, ..i });
        let antes = ed.projeto.camadas.clone();
        ed.ir_para(0);
        ed.tocar_inbetween();
        ed.escolher_final(1, 3);
        assert_eq!(ed.inbetween_teste(), "caminho 1..4 pontos 2 extra 0");
        let giros: Vec<f64> = (0..4).map(|f| ed.projeto.camadas[1].celulas[ed.projeto.camadas[1].celula_no_frame(f).unwrap()].simbolos[0].rot.round()).collect();
        assert_eq!(giros, [0.0, 30.0, 60.0, 90.0]);
        assert!(ed.fantasmas().is_some());
        ed.cancelar_inbetween();
        assert_eq!(ed.projeto.camadas, antes);
        // com outra coisa no frame, oferece uma camada só dele
        ed.ir_para(0);
        pintar(&mut ed, 4, [0, 0, 200, 255]);
        ed.tocar_inbetween();
        ed.escolher_final(1, 3);
        assert_eq!(ed.inbetween_teste(), "oferecer camada");
    }

    #[test]
    fn desenhar_no_a_nao_perde_o_giro() {
        use clipbook_nucleo::{Giro, Lado, Movimento, PontoCaminho};
        let mut ed = editor("reabrir");
        virar(&mut ed, "Robô");
        let i = ed.simbolo_escolhido().unwrap().2;
        let b = Instancia { p: [50.0, 40.0], rot: 90.0, ..i.clone() };
        ed.projeto.camadas[1].celulas.truncate(1);
        ed.projeto.camadas[1].celulas.push(Celula { simbolos: vec![b.clone()], ..Celula::vazia(1) });
        let giro = Giro { lado: Lado::Horario, voltas: 2 };
        let m = Movimento { id: 77, pontos: vec![PontoCaminho::em(i.p), PontoCaminho::em(b.p)], velocidade: [0.42, 0.0, 0.58, 1.0], giro, ..Movimento::vazio() };
        ed.projeto.criar_movimento(1, 0, 1, m, 5);
        ed.soltar_simbolo();
        ed.ir_para(0);
        pintar(&mut ed, 4, [0, 0, 200, 255]);
        let antes: Vec<_> = (0..7).map(|f| tela(&ed, f)).collect();
        assert_eq!(ed.reabrir_para_teste(), giro);
        assert_eq!((0..7).map(|f| tela(&ed, f)).collect::<Vec<_>>(), antes);
        assert_eq!((ed.projeto.camadas[1].movimentos.len(), ed.projeto.camadas[2].movimentos.len()), (0, 1));
    }

    #[test]
    fn mesmo_desenho_oferece_symbol() {
        let mut ed = editor("igual");
        let outro = quadrado(&ed.projeto, 40, 40, [0, 0, 0, 255]);
        let id = ed.projeto.adicionar_desenho(outro);
        ed.projeto.camadas[1].celulas[1] = Celula::vazia(2);
        ed.projeto.camadas[1].celulas.push(Celula::com(id, 1));
        let antes: Vec<_> = (0..4).map(|f| tela(&ed, f)).collect();
        ed.tocar_inbetween();
        ed.escolher_final(1, 3);
        ed.iguais_para_teste();
        assert_eq!((0..4).map(|f| tela(&ed, f)).collect::<Vec<_>>(), antes);
        assert!(ed.projeto.par_de_simbolos(1, 0, 2).is_some() && ed.frame == 3 && ed.simbolo_escolhido().is_some());
    }

    #[test]
    fn o_cartao_anda_com_o_symbol_e_espera_quando_ele_some() {
        let mut ed = editor("cartao");
        virar(&mut ed, "Robô");
        let cel = ed.projeto.camadas[1].celulas[0].clone();
        ed.projeto.camadas[1].celulas = vec![cel.clone(), cel, Celula::vazia(1)];
        ed.escolher_simbolo(0);
        ed.simbolos.cartao = Some(cartoes::Cartao::Frames);
        ed.simbolos.do_cartao = ed.simbolo_escolhido().map(|e| e.2.simbolo);
        ed.ir_para(1);
        ed.seguir_escolha();
        assert!(ed.simbolo_escolhido().is_some() && !ed.cartao_esperando());
        ed.ir_para(2);
        ed.seguir_escolha();
        assert!(ed.simbolo_escolhido().is_none() && ed.cartao_esperando(), "não está neste frame: o cartão espera");
        ed.ir_para(0);
        ed.seguir_escolha();
        assert!(ed.simbolo_escolhido().is_some());
        ed.simbolos.cartao = None;
        ed.ir_para(1);
        ed.seguir_escolha();
        assert!(ed.simbolo_escolhido().is_none(), "sem cartão, trocar de frame solta o symbol");
    }

    #[test]
    fn pastas_symbols_de_fora_filtros_e_presos_voltam_do_disco() {
        use clipbook_nucleo::{Camera, Chave, Pose, Repetido};
        let mut outro = editor("de_fora");
        virar(&mut outro, "Robô");
        let mut ed = editor("tudo");
        virar(&mut ed, "Robô");
        ed.mudar_simbolo(|i| {
            (i.filtros.sombra.ligada, i.filtros.desfoque.ligado, i.cor.brilho, i.cor.canais, i.vel) = (true, true, 0.3, [1.0, 0.5, -1.0], 2.0);
            i.modo = ModoSimbolo::Clipe;
        });
        ed.firmar_simbolo();
        let pasta = ed.historico.tudo(&mut ed.projeto, |p| p.nova_pasta("Gente"));
        let ids: Vec<u64> = outro.projeto.simbolos.iter().map(|s| s.id).collect();
        let origem = outro.projeto.clone();
        let vieram = ed.historico.tudo(&mut ed.projeto, |p| p.trazer_simbolos(&outro.projeto, &ids, Repetido::FicarComOsDois, Some(pasta)));
        assert_eq!((ed.projeto.simbolos.len(), vieram.len()), (2, 1));
        assert!(ed.projeto.simbolos[0].nome != ed.projeto.simbolos[1].nome && ed.projeto.simbolo(vieram[0]).unwrap().pasta == Some(pasta));
        assert!(outro.projeto.simbolos == origem.simbolos && outro.projeto.camadas == origem.camadas, "a origem não muda");
        let c = ed.projeto.nova_camada();
        ed.projeto.camadas[c].celulas = vec![Celula { simbolos: vec![Instancia { rot: 30.0, ..Instancia::nova(vieram[0], [20.0, 14.0]) }], ..Celula::vazia(4) }];
        let pai = ed.projeto.identificar(c, 0, 0);
        assert!(ed.projeto.prender(1, 0, Some(pai), 0.0));
        ed.projeto.mexer_simbolos(c, 0, |v| (v[0].p, v[0].rot) = ([44.0, 30.0], 75.0));
        ed.projeto.camera = Some(Camera { chaves: vec![Chave::nova(0u32, Pose::do_canvas(80, 60)), Chave::nova(1.37, Pose { c: [30.0, 30.0], z: 1.5, r: 10.0 })], ..Camera::nova(80, 60) });
        ed.mudou_estrutura(0.0);
        let antes: Vec<_> = (0..4).map(|f| tela(&ed, f)).collect();
        assert_eq!(ed.salvar(), None);
        let (p, avisos) = clipbook_arquivo::carregar_pasta(&ed.dir).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        assert_eq!((&p.simbolos, &p.pastas, &p.camadas), (&ed.projeto.simbolos, &ed.projeto.pastas, &ed.projeto.camadas));
        assert_eq!(p.camera, ed.projeto.camera);
        assert_eq!((0..4).map(|f| compor(&Cena::simples(&p, f))).collect::<Vec<_>>(), antes);
        // trocar: continua um só, e o desfazer devolve o daqui
        let n = ed.projeto.simbolos.len();
        ed.historico.tudo(&mut ed.projeto, |p| p.trazer_simbolos(&outro.projeto, &ids, Repetido::Trocar, None));
        assert_eq!(ed.projeto.simbolos.len(), n);
        ed.desfazer(0.0);
        assert_eq!(ed.projeto.simbolos, p.simbolos);
    }

    #[test]
    fn no_laco_o_desfazer_volta_uma_acao_de_cada_vez() {
        let mut ed = editor("laco");
        ed.ferramenta = Ferramenta::Laco;
        let antes = tela(&ed, 0);
        assert_eq!(ed.selecionar_tudo(), None);
        let estados: Vec<_> = (0..3)
            .map(|k| {
                let e = ed.selecao.as_ref().unwrap().flut.estado();
                ed.marcar_passo();
                let f = &mut ed.selecao.as_mut().unwrap().flut;
                match k {
                    0 => f.escala = [2.0, 1.0],
                    1 => f.escala[1] = 1.5,
                    _ => f.centro[0] += 9.0,
                }
                e
            })
            .collect();
        for e in estados.iter().rev() {
            assert!(ed.desfazer_na_selecao());
            assert!(ed.selecao.as_ref().unwrap().flut.estado() == *e);
        }
        ed.confirmar_selecao();
        assert_eq!(tela(&ed, 0), antes);
    }
}
