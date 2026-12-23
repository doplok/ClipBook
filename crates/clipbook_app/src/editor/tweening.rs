//! A camada Tweening no Animador Avançado: um symbol que anda sozinho entre keyframes.
//!
//! Estar na camada já é ter o symbol dela na mão. Mexer num instante sem keyframe cria um. Um
//! arrasto inteiro é um passo só do desfazer.

use clipbook_nucleo::{ritmo, Camada, ChaveTween, Curva, Instancia, Parte, Tween, FOLGA_CHAVES, MAX_TWEENINGS, PRONTAS};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui};

use super::camera::no_frame;
use super::inbetween::{cheio, moldura};
use super::menu::cabecalho;
use super::simbolos::cartoes::Cartao;
use super::simbolos::{folha, segmento, Janela, DOIS_TOQUES};
use super::Editor;
use crate::configuracoes::Layout;
use crate::icones::{self, Icone};
use crate::tema::*;

/// O trecho com tween, na timeline.
const LILAS_CLARO: Color32 = Color32::from_rgb(0xC9, 0xAB, 0xFF);
const CINZA: Color32 = Color32::from_rgb(0xA9, 0xA9, 0xA9);
const PRETO: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
pub(super) const CAMINHO: Color32 = Color32::from_rgb(0x5A, 0xA9, 0xFF);
/// "preso em X", embaixo do trecho.
const AZUL_PRESO: Color32 = Color32::from_rgb(0x24, 0x50, 0x7C);
/// Alcance do dedo nas bolinhas da timeline.
const ALCANCE: f32 = 22.0;

/// As abas do gráfico: nome e cor da curva.
const ABAS: [(&str, Color32); 5] = [
    ("Tudo", Color32::from_rgb(0xF2, 0xF2, 0xF2)),
    ("Posição", Color32::from_rgb(0x8F, 0xB9, 0x96)),
    ("Giro", Color32::from_rgb(0x5A, 0xA9, 0xFF)),
    ("Tamanho", Color32::from_rgb(0x8B, 0xD4, 0x50)),
    ("Cor", Color32::from_rgb(0xFF, 0x8A, 0xD0)),
];

struct ArrastoChave {
    camada: usize,
    i: usize,
    base: Vec<Camada>,
    total: f64,
}

#[derive(Default)]
pub(super) struct EstadoTween {
    /// O gráfico de velocidade está aberto.
    pub grafico: bool,
    /// A aba dele: 0 = Tudo, e depois as de [`Parte::TODAS`].
    aba: usize,
    /// A bolinha do gráfico que está na mão.
    alca: Option<usize>,
    /// Copiar, Colar e Apagar do keyframe deste instante.
    balao: Option<(f64, Pos2, f64)>,
    copiada: Option<Instancia>,
    movimento: Option<Vec<ChaveTween>>,
    arrasto: Option<ArrastoChave>,
    /// O trecho cujo caminho o dedo está puxando.
    puxando: Option<usize>,
    toque_na_bolinha: f64,
    /// Esperando o toque em quem vai levar o symbol.
    pub prendendo: bool,
    avisou: bool,
    /// "Usar symbol" num ponto vazio: a camada e o instante em que o escolhido entra.
    pub encher: Option<(usize, f64)>,
}

impl EstadoTween {
    pub fn fechar(&mut self) {
        (self.grafico, self.alca, self.balao, self.puxando, self.prendendo) = (false, None, None, None, false);
    }
    pub fn na_mao(&self) -> bool {
        self.arrasto.is_some() || self.puxando.is_some()
    }
    /// O dedo virou gesto de zoom. `true` = estava puxando o caminho.
    pub fn largar(&mut self) -> bool {
        self.puxando.take().is_some()
    }
    pub fn fechar_balao(&mut self) -> bool {
        self.balao.take().is_some()
    }
}

fn anda(v: &Curva, x: f64) -> f64 {
    if v.d.is_empty() { v.em(x) } else { x + v.em(x) }
}

/// A curva desenhada em `r`, de (0, 0) embaixo a (1, 1) em cima.
fn risco(v: &Curva, r: Rect, n: usize, st: Stroke) -> Shape {
    let no = |x: f64| pos2(r.min.x + r.width() * x as f32, r.max.y - r.height() * anda(v, x) as f32);
    Shape::line((0..=n).map(|k| no(k as f64 / n as f64)).collect(), st)
}

/// Um botão da barra: ícone com o nome embaixo.
pub(super) struct BotaoDaBarra {
    pub nome: &'static str,
    pub icone: Icone,
    pub ligado: bool,
    pub usado: bool,
    pub apagado: bool,
}

impl Editor {
    // ------------------------------------------------------------ estado

    /// A camada atual é Tweening e o dedo mexe nela?
    pub(super) fn tween_escolhida(&self) -> bool {
        !self.cam.escolhida && self.mover.is_none() && self.layout == Layout::Avancado && self.projeto.camadas.get(self.camada).is_some_and(|c| c.tweening()) && !self.inbetween_em_uso()
    }

    /// A agulha para em qualquer instante?
    pub(super) fn agulha_livre(&self) -> bool {
        self.cam.escolhida || self.tween_escolhida()
    }

    pub(super) fn normais(&self) -> usize {
        self.projeto.camadas.iter().filter(|c| !c.tweening() && !c.background).count()
    }

    /// O keyframe que manda no instante atual (o primeiro, antes dele).
    fn trecho_do_tween(&self) -> Option<usize> {
        let t = self.projeto.camadas.get(self.camada)?.tween.as_ref()?;
        Some(t.antes_de(self.instante()).unwrap_or(0))
    }

    /// O trecho vai de um keyframe até outro que aparece?
    fn trecho_inteiro(&self) -> Option<usize> {
        let k = self.trecho_do_tween()?;
        let v = &self.projeto.camadas[self.camada].tween.as_ref()?.chaves;
        (!v[k].vazio && v[k].frame <= self.instante() + 1e-9 && v.get(k + 1).is_some_and(|b| !b.vazio)).then_some(k)
    }

    fn trecho_com_tween(&self) -> Option<usize> {
        self.trecho_inteiro().filter(|&k| self.projeto.camadas[self.camada].tween.as_ref().unwrap().chaves[k].tween.is_some())
    }

    /// Passa para outra camada pelo toque no nome, na linha ou no symbol dela.
    pub(super) fn escolher_camada(&mut self, c: usize) {
        if c != self.camada {
            self.confirmar_selecao();
            self.soltar_simbolo();
            self.tw.fechar();
        }
        self.cam.fechar();
        self.camada = c;
        self.recompor = true;
        if !self.agulha_livre() {
            self.fracao = 0.0;
        } else {
            self.painel_aberto = false;
            self.folheando = None;
        }
    }

    /// O OK: vai para a camada normal mais perto.
    pub(super) fn sair_do_tween(&mut self) {
        self.soltar_simbolo();
        self.tw.fechar();
        self.simbolos.cartao = None;
        let aqui = self.camada;
        let v = &self.projeto.camadas;
        // a de baixo primeiro: costuma ser o desenho que o symbol cobre
        if let Some(c) = (0..v.len()).filter(|&c| !v[c].tweening()).min_by_key(|&c| (c.abs_diff(aqui), c > aqui)) {
            self.escolher_camada(c);
        }
        self.fracao = 0.0;
    }

    /// No Animador Iniciante não há camada Tweening para mexer: fica numa normal.
    pub(super) fn conferir_tween(&mut self) {
        let tween = self.projeto.camadas.get(self.camada).is_some_and(|c| c.tweening());
        if tween && self.layout != Layout::Avancado {
            self.sair_do_tween();
            self.aviso_pendente = Some(t!("Camadas Tweening são do Modo Completo. Elas continuam tocando aqui.").into());
        }
        if self.tw.grafico && (!tween || self.trecho_com_tween().is_none()) && !self.tocando {
            self.tw.grafico = false;
        }
        if self.tw.prendendo && (self.tocando || self.simbolo_escolhido().is_none()) {
            self.tw.prendendo = false;
        }
        if self.tocando {
            self.tw.balao = None;
        }
    }

    // ------------------------------------------------------------ camada nova

    pub(super) fn cabe_tweening(&mut self) -> bool {
        let cabe = self.projeto.camadas.iter().filter(|c| c.tweening()).count() < MAX_TWEENINGS;
        if !cabe {
            self.aviso_pendente = Some(tf!("Limite de {MAX_TWEENINGS} camadas Tweening", MAX_TWEENINGS = MAX_TWEENINGS));
        }
        cabe
    }

    /// + → Tweening (relatório 4.1): a camada nasce na hora, vazia, e já abre para desenhar.
    pub(super) fn pedir_tweening(&mut self) {
        if !self.cabe_tweening() {
            return;
        }
        self.confirmar_selecao();
        self.soltar_simbolo();
        (self.tocando, self.painel_camadas) = (false, false);
        let (abaixo, f) = (self.camada, self.frame as f64);
        let mut nova = 0;
        self.estrutura(self.agora, |p| nova = p.nova_tweening_vazia(abaixo, f));
        self.escolher_camada(nova);
        self.fracao = 0.0;
        self.rolar_ate_a_camada(nova);
        self.desenhar_no_tween();
    }

    /// O ponto atual da camada Tweening está vazio (sem symbol)?
    pub(super) fn ponto_vazio(&self) -> bool {
        self.projeto.tween_em(self.camada, self.instante()).is_none()
    }

    /// "Transformar em Tweening", na ficha da camada.
    pub(super) fn transformar_em_tweening(&mut self, c: usize) {
        if !self.cabe_tweening() || self.camada_bloqueada(c) {
            return;
        }
        self.confirmar_selecao();
        self.soltar_simbolo();
        let mut s = None;
        self.historico.abrir_grupo();
        self.historico.tudo(&mut self.projeto, |p| s = p.transformar_em_tweening(c));
        self.historico.fechar_grupo();
        let Some(s) = s else {
            self.aviso_pendente = Some(t!("Esta camada não pode virar Tweening").into());
            return;
        };
        self.mudou_estrutura(self.agora);
        self.usou_simbolo(s);
        self.escolher_camada(c);
        self.aviso_pendente = Some(t!("Pronto: os frames continuam tocando dentro do symbol. Ande na timeline e arraste.").into());
    }

    pub(super) fn criar_tweening(&mut self, simbolo: u64) {
        if let Err(e) = self.pode_entrar(simbolo) {
            self.aviso_pendente = Some(e);
            return;
        }
        // "Usar symbol" num ponto vazio: entra no keyframe dali
        let alvo = self.tw.encher.take().or_else(|| self.projeto.camadas[self.camada].tweening().then(|| (self.camada, self.instante())));
        if let Some((c, f)) = alvo.filter(|&(c, _)| self.projeto.camadas.get(c).is_some_and(|x| x.tweening())) {
            self.estrutura(self.agora, |p| {
                p.encher_chave(c, f, simbolo);
            });
            self.escolher_camada(c);
            self.usou_simbolo(simbolo);
            self.aviso_pendente = Some(t!("Pronto! Ande na timeline e arraste o symbol").into());
            return;
        }
        let i = Instancia { p: self.pose_agora().c, ..Instancia::nova(simbolo, self.projeto.centro_do_simbolo(simbolo)) };
        let (abaixo, f) = (self.camada, self.frame);
        let mut nova = 0;
        self.estrutura(self.agora, |p| nova = p.nova_tweening(abaixo, i, f as f64));
        self.escolher_camada(nova);
        self.fracao = 0.0;
        self.usou_simbolo(simbolo);
        self.rolar_ate_a_camada(nova);
        self.aviso_pendente = Some(tf!("Pronto: 1 keyframe no frame {}. Agora ande na timeline e arraste o symbol.", f + 1));
    }

    // ------------------------------------------------------------ barra

    pub(super) fn barra_de_botoes(&mut self, ui: &mut Ui, botoes: &[BotaoDaBarra]) -> Option<&'static str> {
        self.barra_de_botoes_com(ui, botoes, false)
    }

    /// `lixeira`: a lixeira vermelha fixa na ponta direita (relatório seção 6). Devolve "Lixeira".
    pub(super) fn barra_de_botoes_com(&mut self, ui: &mut Ui, botoes: &[BotaoDaBarra], lixeira: bool) -> Option<&'static str> {
        let (mut area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
        let mut tocou = None;
        if lixeira {
            let lx = Rect::from_min_max(pos2(area.max.x - 50.0, area.min.y + 2.0), pos2(area.max.x, area.max.y - 2.0));
            area.max.x = lx.min.x - 4.0;
            let resp = ui.interact(lx, Id::unique("lixeira da barra"), Sense::click());
            let fundo = Color32::from_rgb(0x4A, 0x28, 0x25);
            ui.painter().rect_filled(lx, 14, if resp.is_pointer_button_down_on() { fundo.gamma_multiply(1.3) } else { fundo });
            icones::desenhar(ui.painter(), icones::area(lx.center(), 24.0), Icone::Lixo, VERMELHO);
            self.linhas.lugares.botoes.insert("lixeira", lx.center());
            if resp.clicked() {
                tocou = Some("Lixeira");
            }
        }
        let l = (area.width() / botoes.len() as f32).min(64.0);
        let x0 = area.center().x - l * botoes.len() as f32 / 2.0;
        for (k, b) in botoes.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x0 + l * k as f32, area.min.y), vec2(l, area.height())).shrink2(vec2(1.5, 1.0));
            let resp = ui.interact(r, Id::unique(("barra de botões", k)), Sense::click());
            let p = ui.painter();
            let tinta = if b.ligado { Color32::BLACK } else { TEXTO };
            let apaga = |c: Color32| if b.apagado { c.gamma_multiply(0.4) } else { c };
            p.rect_filled(r, 13, if b.ligado { DESTAQUE } else { PAINEL });
            icones::desenhar(p, icones::area(pos2(r.center().x, r.min.y + 18.0), 21.0), b.icone, apaga(tinta));
            p.text(pos2(r.center().x, r.max.y - 11.0), Align2::CENTER_CENTER, crate::idioma::tr(&b.nome), FontId::proportional(if b.nome.len() > 7 { 10.2 } else { 12.0 }), apaga(tinta));
            if b.usado {
                p.circle_filled(r.right_top() + vec2(-9.0, 9.0), 3.5, if b.ligado { Color32::BLACK } else { DESTAQUE });
            }
            self.linhas.lugares.botoes.insert(b.nome, r.center());
            if resp.clicked() {
                tocou = Some(b.nome);
            }
        }
        tocou
    }

    /// Esperando o toque em quem vai levar: o que fazer, e como desistir.
    pub(super) fn barra_prendendo(&mut self, ui: &mut Ui) {
        let nome = self.nome_do_escolhido();
        ui.horizontal_centered(|ui| {
            let b = ui.add(egui::Button::new(t!("Cancelar")).min_size(vec2(84.0, 42.0)).corner_radius(14).fill(PAINEL_CLARO));
            self.linhas.lugares.botoes.insert(t!("Cancelar"), b.rect.center());
            if b.clicked() {
                self.tw.prendendo = false;
            }
            ui.add(egui::Label::new(egui::RichText::new(tf!("Toque em quem vai levar {nome}", nome = nome)).size(14.5)).truncate().selectable(false));
        });
    }

    fn nome_do_escolhido(&self) -> String {
        if self.tween_escolhida() {
            return self.projeto.camadas[self.camada].nome.clone();
        }
        self.simbolo_escolhido().and_then(|(.., i)| self.projeto.simbolo(i.simbolo).map(|s| s.nome.clone())).unwrap_or_else(|| t!("o symbol").into())
    }

    pub(super) fn barra_do_tween(&mut self, ui: &mut Ui) {
        let Some(t) = self.projeto.camadas[self.camada].tween.clone() else { return };
        let k = self.trecho_do_tween().unwrap_or(0);
        let aqui = t.chave_em(self.instante()).is_some();
        let inteiro = self.trecho_inteiro().is_some();
        let com = self.trecho_com_tween().is_some();
        let preso = t.chaves[k].i.pai.is_some();
        let i = self.simbolo_escolhido().map(|e| e.2);
        let b = |nome, icone, ligado, apagado| BotaoDaBarra { nome, icone, ligado, usado: false, apagado };
        let cor = BotaoDaBarra { usado: i.as_ref().is_some_and(|i| !i.cor.neutra() || i.opacidade != 1.0), ..b("Cor", Icone::Cor, self.simbolos.cartao == Some(Cartao::Cor), i.is_none()) };
        let vazio = self.ponto_vazio();
        let botoes = [
            // Desenhar fica onde era o OK (relatório 4.3)
            b("Desenhar", Icone::Pincel, true, false),
            b("Keyframe", Icone::Keyframe, aqui, false),
            if vazio { b("Usar symbol", Icone::Symbols, false, false) } else { b("Tween", Icone::Tween, com, !inteiro) },
            b("Veloc.", Icone::Velocidade, self.tw.grafico, !com),
            if preso { b("Soltar", Icone::Soltar, false, false) } else { b("Prender", Icone::Elo, false, i.is_none()) },
            cor,
            b("Mais", Icone::Menu, false, false),
        ];
        let Some(nome) = self.barra_de_botoes(ui, &botoes) else { return };
        let (c, f) = (self.camada, self.instante());
        if self.tocando {
            self.parar_play();
        }
        self.firmar_simbolo();
        self.tw.balao = None;
        let escondido = t!("Ele não aparece neste instante");
        match nome {
            "Desenhar" if vazio && self.camada_bloqueada(c) => {}
            "Desenhar" if vazio => return self.desenhar_no_tween(),
            "Desenhar" => {
                self.simbolos.cartao = None;
                return self.abrir_escolhido();
            }
            "Usar symbol" => {
                self.tw.encher = Some((c, f));
                self.simbolos.cartao = None;
                return self.abrir_para_tweening();
            }
            "Mais" => {
                (self.simbolos.cartao, self.tw.grafico) = (None, false);
                self.simbolos.janela = Some(Janela::Mais);
                return;
            }
            "Cor" if i.is_none() => self.aviso_pendente = Some(escondido.into()),
            "Cor" => {
                self.tw.grafico = false;
                self.simbolos.cartao = (self.simbolos.cartao != Some(Cartao::Cor)).then_some(Cartao::Cor);
                return;
            }
            "Veloc." if !com => self.aviso_pendente = Some(t!("Vá para um trecho com tween (roxo)").into()),
            "Veloc." => {
                self.simbolos.cartao = None;
                self.tw.grafico = !self.tw.grafico;
                return;
            }
            "Prender" if i.is_none() => self.aviso_pendente = Some(escondido.into()),
            "Prender" => {
                self.simbolos.cartao = None;
                self.comecar_a_prender();
            }
            _ if self.camada_bloqueada(c) => {}
            "Keyframe" if aqui => self.apagar_chave_tween(f),
            "Keyframe" => self.estrutura(self.agora, |p| {
                p.chave_nova(c, f);
            }),
            "Tween" if !inteiro => self.aviso_pendente = Some(t!("Depois do último keyframe nada se move. Crie outro mais para a frente.").into()),
            "Tween" => {
                self.estrutura(self.agora, |p| {
                    let x = &mut p.camadas[c].tween.as_mut().unwrap().chaves[k].tween;
                    *x = if x.is_some() { None } else { Some(Tween::default()) };
                });
                self.aviso_pendente = Some(if com { t!("Sem tween: fica parado e pula no próximo keyframe") } else { t!("Tween ligado neste trecho") }.into());
            }
            "Soltar" => self.soltar_de_quem_leva(),
            _ => {}
        }
        self.tw.grafico = false;
    }

    fn apagar_chave_tween(&mut self, f: f64) {
        let c = self.camada;
        let Some(t) = &self.projeto.camadas[c].tween else { return };
        if t.chaves.len() < 2 {
            self.aviso_pendente = Some(t!("A camada precisa de pelo menos um keyframe").into());
        } else if let Some(i) = t.chave_em(f).filter(|_| !self.camada_bloqueada(c)) {
            self.estrutura(self.agora, |p| {
                p.camadas[c].tween.as_mut().unwrap().tirar_chave(i);
            });
        }
    }

    /// O symbol começa (ou deixa) de aparecer daqui em diante.
    fn sumir_ou_aparecer(&mut self) {
        let (c, f) = (self.camada, self.instante());
        if self.camada_bloqueada(c) {
            return;
        }
        let some = self.projeto.tween_em(c, f).is_some();
        let sem_nada = self.projeto.tween_sempre(c, f).is_none_or(|i| i.simbolo == 0);
        if !some && sem_nada {
            self.aviso_pendente = Some(t!("Aqui não há symbol: toque em Desenhar ou Usar symbol").into());
            return;
        }
        self.estrutura(self.agora, |p| {
            if some {
                p.chave_vazia(c, f);
                return;
            }
            let Some(k) = p.chave_nova(c, f) else { return };
            let v = &mut p.camadas[c].tween.as_mut().unwrap().chaves;
            (v[k].vazio, v[k].tween) = (false, Some(Tween::default()));
        });
        self.aviso_pendente = Some(if some { t!("Keyframe vazio: some daqui até o próximo keyframe") } else { t!("Aparece de novo a partir daqui") }.into());
    }

    // ------------------------------------------------------------ dedo no canvas

    /// A bolinha que puxa o caminho: o trecho e onde ela está. Some perto do symbol e nos caminhos curtos.
    fn bolinha_do_caminho(&self, para_tela: &impl Fn([f32; 2]) -> Pos2) -> Option<(usize, Pos2)> {
        let k = self.trecho_com_tween().filter(|_| !self.tocando && !self.tw.prendendo)?;
        if self.tw.puxando.is_none() && (self.tw.grafico || self.simbolos.cartao.is_some()) {
            return None;
        }
        let tela = |q: [f64; 2]| para_tela(q.map(|v| v as f32));
        let m = tela(self.projeto.meio_do_trecho(self.camada, k)?);
        if self.tw.puxando == Some(k) {
            return Some((k, m));
        }
        let v = self.projeto.caminho_do_trecho(self.camada, k, 2);
        let (a, b) = (tela(v[0]), tela(v[1]));
        let i = self.projeto.tween_em(self.camada, self.instante())?;
        (a.distance(m) + m.distance(b) >= 60.0 && tela(i.p).distance(m) >= 26.0).then_some((k, m))
    }

    pub(super) fn usar_tween(&mut self, ctx: &egui::Context, resp: &egui::Response, para_canvas: &impl Fn(Pos2) -> Pos2, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        let c = self.camada;
        let origem = ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
        let perto = |b: &(usize, Pos2)| origem.is_some_and(|m| m.distance(b.1) < 21.0);
        if resp.clicked() || resp.drag_started() {
            self.tw.balao = None;
            if let Some((k, _)) = self.bolinha_do_caminho(para_tela).filter(perto) {
                if self.camada_bloqueada(c) {
                    return;
                }
                if resp.clicked() {
                    let dois = self.agora - self.tw.toque_na_bolinha < DOIS_TOQUES;
                    self.tw.toque_na_bolinha = if dois { f64::NEG_INFINITY } else { self.agora };
                    if dois {
                        self.estrutura(self.agora, |p| p.puxar_trecho(c, k, None, 0.0));
                        self.aviso_pendente = Some(t!("Caminho reto de novo").into());
                    }
                    return;
                }
                self.firmar_simbolo();
                self.simbolos.antes = Some(self.projeto.camadas.clone());
                self.tw.puxando = Some(k);
            }
        }
        if let Some(k) = self.tw.puxando {
            if let Some(m) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                let q = para_canvas(m);
                let px = (para_canvas(pos2(100.0, 0.0)) - para_canvas(Pos2::ZERO)).length() as f64 / 100.0;
                self.projeto.puxar_trecho(c, k, Some([q.x as f64, q.y as f64]), 6.0 * px);
                self.recompor = true;
            } else {
                self.tw.puxando = None;
                self.firmar_simbolo();
            }
            return;
        }
        self.usar_simbolo(ctx, resp, para_canvas, para_tela);
    }

    /// O caminho inteiro, com um pontinho por frame: juntos, devagar; longe, rápido.
    pub(super) fn desenhar_tween(&mut self, p: &Painter, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        if !self.tween_escolhida() || self.tocando || self.tw.prendendo || !self.projeto.camadas[self.camada].visivel {
            return;
        }
        let c = self.camada;
        let tela = |q: [f64; 2]| para_tela(q.map(|v| v as f32));
        let v = &self.projeto.camadas[c].tween.as_ref().unwrap().chaves;
        let andam: Vec<(f64, f64)> = v.windows(2).filter(|w| w[0].tween.is_some() && !w[0].vazio && !w[1].vazio).map(|w| (w[0].frame, w[1].frame)).collect();
        let frames: f64 = andam.iter().map(|(a, b)| b - a).sum();
        let salto = (frames / 120.0).ceil().max(1.0);
        for (a, b) in andam {
            let mut t: Vec<f64> = vec![a];
            let mut f = a.floor() + salto;
            while f < b - 1e-6 {
                t.push(f);
                f += salto;
            }
            // um nada antes do fim: em cima dele já vale o keyframe seguinte
            t.push(b - 1e-7);
            let pts: Vec<Pos2> = t.iter().filter_map(|&f| self.projeto.tween_em(c, f)).map(|i| tela(i.p)).collect();
            let curto = pts.first().zip(pts.last()).is_none_or(|(a, b)| pts.len() < 3 && a.distance(*b) < 1.0);
            if curto {
                continue;
            }
            p.add(Shape::line(pts.clone(), Stroke::new(4.0, Color32::from_black_alpha(70))));
            p.add(Shape::line(pts.clone(), Stroke::new(1.6, CAMINHO)));
            for q in &pts[1..pts.len() - 1] {
                p.circle_filled(*q, 2.4, CAMINHO);
            }
        }
        for k in v {
            if let Some(i) = self.projeto.tween_em(c, k.frame) {
                p.circle(tela(i.p), 5.0, PRETO, Stroke::new(2.0, Color32::WHITE));
            }
        }
        if let Some((k, m)) = self.bolinha_do_caminho(para_tela) {
            let curvo = v[k].tween.as_ref().is_some_and(|t| t.al.is_some());
            let (dentro, fora) = if curvo { (CAMINHO, Color32::WHITE) } else { (Color32::from_rgb(0xDC, 0xEB, 0xFF), CAMINHO) };
            p.circle(m, 8.0, dentro, Stroke::new(2.5, fora));
            self.linhas.lugares.botoes.insert("bolinha do caminho", m);
        }
    }

    /// Um arrasto criou um keyframe? Na primeira vez, explica.
    pub(super) fn avisar_keyframe(&mut self, antes: &[Camada]) {
        let n = |v: &[Camada]| v.iter().filter_map(|c| c.tween.as_ref()).map(|t| t.chaves.len()).sum::<usize>();
        if n(&self.projeto.camadas) > n(antes) && !self.tw.avisou {
            self.tw.avisou = true;
            self.aviso_pendente = Some(t!("Keyframe criado sozinho, porque você mexeu aqui").into());
        }
    }

    // ------------------------------------------------------------ copiar e colar

    pub(super) fn copiar_pose(&mut self) {
        let Some(i) = self.projeto.tween_sempre(self.camada, self.instante()) else { return };
        self.tw.copiada = Some(i);
        self.aviso_pendente = Some(t!("Pose copiada: vá para outro instante e cole").into());
    }

    pub(super) fn tem_pose(&self) -> bool {
        self.tw.copiada.is_some()
    }

    /// A pose copiada, neste instante. O symbol, o pivô e os frames de dentro continuam os daqui.
    pub(super) fn colar_pose(&mut self) {
        let Some(q) = self.tw.copiada.clone() else { return };
        if self.simbolo_escolhido().is_none() {
            self.aviso_pendente = Some(t!("Ele não aparece neste instante").into());
            return;
        }
        self.mudar_simbolo(|i| {
            // o mesmo lugar, mesmo que o pivô tenha mudado desde a cópia
            let q = if q.simbolo == i.simbolo { q.com_pivo(i.c) } else { q };
            (i.p, i.rot, i.sx, i.sy, i.inc, i.opacidade) = (q.p, q.rot, q.sx, q.sy, q.inc, q.opacidade);
            (i.cor, i.filtros) = (q.cor, q.filtros);
            if q.simbolo == i.simbolo {
                i.formato = q.formato;
            }
        });
        self.firmar_simbolo();
    }

    fn copiar_movimento(&mut self) {
        let c = self.camada;
        let Some(t) = &self.projeto.camadas[c].tween else { return };
        let mut v = t.chaves.clone();
        for k in &mut v {
            if let Some(i) = self.projeto.tween_sempre(c, k.frame) {
                k.i = Instancia { pai: None, base: None, ..i };
            }
        }
        let n = v.len();
        self.tw.movimento = Some(v);
        self.aviso_pendente = Some(if n == 1 { t!("Copiado: 1 keyframe. Escolha outro symbol e cole.").into() } else { tf!("Copiado: {n} keyframes com as velocidades. Escolha outro symbol e cole.", n = n) });
    }

    fn colar_movimento(&mut self) {
        let (c, f) = (self.camada, self.instante());
        let Some(v) = self.tw.movimento.clone() else { return };
        if self.camada_bloqueada(c) {
            return;
        }
        // nenhum frame é criado: o que passa do fim da animação fica de fora
        let total = self.projeto.duracao() as f64;
        let ini = v[0].frame;
        let v: Vec<_> = v.into_iter().filter(|k| f + k.frame - ini <= total - 1.0 + 1e-6).collect();
        if v.is_empty() {
            return;
        }
        self.estrutura(self.agora, |p| {
            p.colar_movimento(c, f, &v);
        });
        self.aviso_pendente = Some(t!("Colado a partir daqui, saindo de onde este symbol estava").into());
    }

    // ------------------------------------------------------------ janelas

    pub(super) fn janelas_do_tween(&mut self, ctx: &egui::Context) {
        self.balao_do_keyframe(ctx);
        // com o Testar, o cartão continua na tela
        if self.tw.grafico && self.tween_escolhida() && !self.tela_cheia && (!self.tocando || self.so_trecho.is_some()) {
            self.cartao_do_grafico(ctx);
        }
    }

    fn balao_do_keyframe(&mut self, ctx: &egui::Context) {
        let Some((f, onde, desde)) = self.tw.balao else { return };
        let mut tocou = None;
        let mut lugares = Vec::new();
        let tem = self.tem_pose();
        let r = moldura(ctx, "tween_balao", onde, Align2::CENTER_BOTTOM, |ui| {
            ui.horizontal(|ui| {
                for nome in ["Copiar", "Colar", "Apagar"] {
                    let b = ui.add_enabled(nome != "Colar" || tem, egui::Button::new(crate::idioma::tr(&nome)));
                    lugares.push((nome, b.rect.center()));
                    if b.clicked() {
                        tocou = Some(nome);
                    }
                }
            });
        });
        self.linhas.lugares.botoes.extend(lugares);
        let fora = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p)));
        if tocou.is_some() || (fora && self.agora - desde > 0.2) || !self.tween_escolhida() {
            self.tw.balao = None;
        }
        match tocou {
            Some("Copiar") => self.copiar_pose(),
            Some("Colar") => self.colar_pose(),
            Some("Apagar") => self.apagar_chave_tween(f),
            _ => {}
        }
    }

    /// Velocidade do trecho: uma para tudo, ou uma para cada coisa.
    fn cartao_do_grafico(&mut self, ctx: &egui::Context) {
        let Some(k) = self.trecho_com_tween() else { return };
        let c = self.camada;
        let v = &self.projeto.camadas[c].tween.as_ref().unwrap().chaves;
        let (de, ate, tw) = (v[k].frame, v[k + 1].frame, v[k].tween.clone().unwrap());
        let muda = self.projeto.o_que_muda(c, k);
        let separadas = !tw.junto();
        let aba = self.tw.aba;
        let qual = aba.checked_sub(1).map(|q| Parte::TODAS[q]);
        let valendo = tw.parte(qual.unwrap_or(Parte::Posicao)).clone();
        let uma_so = qual.is_some() || !separadas;
        let agora = ((self.instante() - de) / (ate - de)).clamp(0.0, 1.0);
        let (mut nova_aba, mut pronta, mut fechar, mut testar) = (None, None, false, false);
        let (mut puxada, mut alca) = (None, self.tw.alca);
        let mut lugares: Vec<(&'static str, Pos2)> = Vec::new();
        let tela = ctx.content_rect();
        let testando = self.tocando;
        moldura(ctx, "tween_grafico", pos2(tela.center().x, tela.max.y - 8.0), Align2::CENTER_BOTTOM, |ui| {
            let largura = (tela.width() - 36.0).min(356.0);
            ui.set_width(largura);
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(t!("Velocidade")).strong().size(16.0));
                ui.label(egui::RichText::new(tf!("{} até {}", no_frame(de), no_frame(ate))).size(13.0).color(TEXTO_FRACO));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let b = ui.add(cheio(t!("OK")));
                    lugares.push(("ok do cartão", b.rect.center()));
                    fechar = b.clicked();
                    let b = ui.button(if testando { t!("Parar") } else { t!("Testar") });
                    lugares.push((t!("Testar"), b.rect.center()));
                    testar = b.clicked();
                });
            });
            // as abas; o que não muda no trecho fica apagado
            let (r, _) = ui.allocate_exact_size(vec2(largura, 36.0), Sense::hover());
            ui.painter().rect_filled(r, 11, FUNDO);
            // cada aba do tamanho da palavra, que muda com a língua
            let letras = ABAS.map(|(nome, _)| ui.painter().layout_no_wrap(crate::idioma::tr(nome).into(), FontId::proportional(12.6), TEXTO).size().x + 24.0);
            let mut x = r.min.x;
            for (n, (nome, cor)) in ABAS.iter().enumerate() {
                let l = r.width() * letras[n] / letras.iter().sum::<f32>();
                let q = Rect::from_min_size(pos2(x, r.min.y), vec2(l, r.height())).shrink(2.5);
                x += l;
                let resp = ui.interact(q, Id::unique(("aba do gráfico", n)), Sense::click());
                let p = ui.painter();
                let forca = if n > 0 && !muda[n - 1] { 0.45 } else { 1.0 };
                if n == aba {
                    p.rect_filled(q, 9, DESTAQUE);
                }
                let g = p.layout_no_wrap(crate::idioma::tr(nome).into(), FontId::proportional(12.6), if n == aba { Color32::BLACK } else { TEXTO.gamma_multiply(forca) });
                let x0 = q.center().x - (g.size().x + 11.0) / 2.0;
                p.circle(pos2(x0 + 4.0, q.center().y), 4.0, cor.gamma_multiply(forca), if n == aba { Stroke::new(1.0, Color32::BLACK) } else { Stroke::NONE });
                p.galley(pos2(x0 + 11.0, q.center().y - g.size().y / 2.0), g, TEXTO);
                lugares.push((["aba Tudo", "aba Posição", "aba Giro", "aba Tamanho", "aba Cor"][n], q.center()));
                if resp.clicked() {
                    nova_aba = Some(n);
                }
            }
            // o gráfico, com espaço para passar das linhas
            let (g, resp) = ui.allocate_exact_size(vec2(largura, 142.0), Sense::click_and_drag());
            let q = Rect::from_min_max(g.min + vec2(14.0, 27.0), g.max - vec2(14.0, 27.0));
            let no = |x: f64, y: f64| pos2(q.min.x + q.width() * x as f32, q.max.y - q.height() * y as f32);
            let pontos = valendo.alcas().filter(|_| uma_so);
            if let (Some(v), true) = (pontos, resp.drag_started()) {
                let m = ui.input(|i| i.pointer.press_origin()).unwrap_or(g.center());
                let d = v.map(|a| no(a[0], a[1]).distance(m));
                alca = (d[0].min(d[1]) < 36.0).then_some(if d[0] <= d[1] { 0 } else { 1 });
            }
            if let (Some(n), Some(mut v), Some(m)) = (alca, pontos, resp.interact_pointer_pos()) {
                v[n] = [((m.x - q.min.x) / q.width()).clamp(0.0, 1.0) as f64, ((q.max.y - m.y) / q.height()).clamp(-0.22, 1.22) as f64];
                puxada = Some(Curva::simples([v[0][0], v[0][1], v[1][0], v[1][1]]));
            }
            if !resp.dragged() {
                alca = None;
            }
            let p = ui.painter().with_clip_rect(g);
            p.rect_filled(g, 11, FUNDO);
            for y in [0.0, 1.0] {
                p.extend(Shape::dashed_line(&[no(0.0, y), no(1.0, y)], Stroke::new(1.0, DESATIVADO), 3.0, 5.0));
            }
            p.text(no(0.0, 1.0) + vec2(2.0, -4.0), Align2::LEFT_BOTTOM, t!("chegou"), FontId::proportional(10.5), TEXTO_FRACO);
            p.text(no(1.0, 0.0) + vec2(-2.0, 4.0), Align2::RIGHT_TOP, t!("tempo"), FontId::proportional(10.5), TEXTO_FRACO);
            if separadas {
                for (n, parte) in Parte::TODAS.into_iter().enumerate().filter(|(n, parte)| muda[*n] && Some(*parte) != qual) {
                    p.add(risco(tw.parte(parte), q, 60, Stroke::new(2.0, ABAS[n + 1].1.gamma_multiply(if aba == 0 { 0.95 } else { 0.3 }))));
                }
            }
            let curva = puxada.as_ref().unwrap_or(&valendo);
            if uma_so {
                p.add(risco(curva, q, 80, Stroke::new(3.5, ABAS[aba].1)));
                if let Some(v) = curva.alcas() {
                    for (n, o) in [(0, no(0.0, 0.0)), (1, no(1.0, 1.0))] {
                        let a = no(v[n][0], v[n][1]);
                        p.line_segment([o, a], Stroke::new(1.5, Color32::from_gray(0xBB)));
                        p.circle(a, 9.0, ABAS[aba].1, Stroke::new(2.5, if aba == 0 { DESTAQUE } else { Color32::WHITE }));
                        lugares.push((["alça 1", "alça 2"][n], a));
                    }
                }
            }
            p.circle_filled(no(agora, anda(curva, agora)), 4.5, Color32::WHITE);
            // as seis prontas
            let igual = if uma_so { curva.qual() } else { None };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let l = (largura - 20.0) / 6.0;
                for (n, nome) in PRONTAS.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(l, 54.0), Sense::click());
                    let tinta = if igual == Some(n) { Color32::BLACK } else { TEXTO };
                    ui.painter().rect_filled(r, 10, if igual == Some(n) { DESTAQUE } else { PAINEL_CLARO });
                    let g = Rect::from_center_size(r.center() - vec2(0.0, 8.0), vec2(25.0, 17.0));
                    ui.painter().add(risco(&Curva::pronta(n), g, 24, Stroke::new(2.2, tinta)));
                    ui.painter().text(pos2(r.center().x, r.max.y - 10.0), Align2::CENTER_CENTER, crate::idioma::tr(&nome), FontId::proportional(10.8), tinta);
                    lugares.push((nome, r.center()));
                    if resp.clicked() {
                        pronta = Some(Curva::pronta(n));
                    }
                }
            });
            let frase = match qual {
                None if separadas => t!("Cada coisa tem a sua velocidade. Escolher uma aqui iguala todas.").into(),
                None => t!("Vale para tudo. Toque em Giro, por exemplo, para separar.").into(),
                Some(_) if !muda[aba - 1] => tf!("{} não muda neste trecho.", crate::idioma::tr(ABAS[aba].0)),
                Some(_) if curva.alcas().is_none() => t!("Esta não tem bolinhas. Escolha Suave para puxar.").into(),
                Some(_) => {
                    let nome = crate::idioma::tr(ABAS[aba].0);
                    tf!("Só {}. Puxe as bolinhas; pode passar da linha.", if crate::idioma::ingles() { nome.to_string() } else { nome.to_lowercase() })
                },
            };
            ui.add(egui::Label::new(egui::RichText::new(crate::idioma::tr(&frase)).size(12.6).color(TEXTO_FRACO)).selectable(false));
        });
        self.linhas.lugares.botoes.extend(lugares);
        self.tw.alca = alca;
        if let Some(n) = nova_aba {
            self.tw.aba = n;
        }
        let por = |tw: &mut Tween, v: &Curva| match qual {
            Some(p) => *tw.parte_mut(p) = v.clone(),
            None => Parte::TODAS.into_iter().for_each(|p| *tw.parte_mut(p) = v.clone()),
        };
        if pronta.is_some() || puxada.is_some() {
            if self.camada_bloqueada(c) {
                self.tw.alca = None;
            } else {
                if self.simbolos.antes.is_none() {
                    self.simbolos.antes = Some(self.projeto.camadas.clone());
                }
                let t = self.projeto.camadas[c].tween.as_mut().unwrap().chaves[k].tween.as_mut().unwrap();
                por(t, pronta.as_ref().or(puxada.as_ref()).unwrap());
                self.recompor = true;
            }
        }
        // um passo do desfazer por toque, ou por arrasto
        if self.tw.alca.is_none() && self.simbolos.pega.is_none() && self.tw.puxando.is_none() {
            self.firmar_simbolo();
        }
        if testar && testando {
            self.parar_play();
        } else if testar {
            self.testar_trecho(de, ate);
        }
        if fechar {
            self.parar_play();
            self.tw.grafico = false;
        }
    }

    /// Tudo o que não cabe na barra.
    pub(super) fn janela_mais_do_tween(&mut self, ctx: &egui::Context) {
        let (c, f) = (self.camada, self.instante());
        let (nome, suavidade) = (self.projeto.camadas[c].nome.clone(), self.projeto.camadas[c].tween.as_ref().map_or(60, |t| t.suavidade));
        let aparece = self.simbolo_escolhido().map(|e| e.2);
        let some = self.projeto.tween_em(c, f).is_some();
        let fps = self.projeto.fps;
        let (mut novo, mut tocou, mut soltou, mut liso) = (aparece.clone(), None, false, None);
        let tem_movimento = self.tw.movimento.is_some();
        let fechar = folha(ctx, "tween_mais", false, |ui, largura| {
            let (_, x) = cabecalho(ui, largura, &nome, false);
            if let (Some(i), Some(novo)) = (&aparece, &mut novo) {
                self.animacao_de_dentro(ui, largura, i, novo);
                soltou = Self::linha_da_opacidade(ui, largura, i, novo, 0.0);
            }
            // o movimento, a 30 ou 60; mostra o número de verdade
            let numeros = [60u8, 30].map(|s| {
                let (video, cada) = ritmo(fps, s);
                video / cada
            });
            if numeros[0] != numeros[1] {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(88.0, 40.0), egui::Label::new(t!("Suavidade")).selectable(false));
                    let nomes: [&'static str; 2] = numeros.map(|n| match n {
                        60 => t!("60 fps"),
                        56 => t!("56 fps"),
                        50 => t!("50 fps"),
                        48 => t!("48 fps"),
                        30 => t!("30 fps"),
                        28 => t!("28 fps"),
                        25 => t!("25 fps"),
                        24 => t!("24 fps"),
                        _ if n > 40 => t!("Mais lisa"),
                        _ => t!("Mais leve"),
                    });
                    liso = segmento(ui, largura - 96.0, &nomes, (suavidade < 60) as usize);
                });
            }
            ui.add_space(2.0);
            let mut grupos: Vec<&[&'static str]> = vec![if some { &["Keyframe vazio"] } else { &["Aparecer daqui"] }, &["Copiar movimento", "Colar movimento"]];
            if aparece.is_some() {
                grupos.extend([&["Frames", "Filtros", "Forma"][..], &["Editar por dentro", "Trocar symbol"], &["Tamanho original", "Espelhar"]]);
            }
            for grupo in grupos {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let l = (largura - 8.0 * (grupo.len() as f32 - 1.0)) / grupo.len() as f32;
                    for &t in grupo {
                        let r = ui.add_enabled(t != "Colar movimento" || tem_movimento, egui::Button::new(egui::RichText::new(crate::idioma::tr(&t)).size(15.0)).min_size(vec2(l, 44.0)).corner_radius(12).fill(PAINEL_CLARO));
                        self.linhas.lugares.botoes.insert(t, r.rect.center());
                        if r.clicked() {
                            tocou = Some(t);
                        }
                    }
                });
            }
            x
        });
        if let (Some(i), Some(novo)) = (&aparece, novo) {
            let so_opacidade = novo == Instancia { opacidade: novo.opacidade, ..i.clone() };
            if novo != *i {
                self.mudar_simbolo(|i| *i = novo);
            }
            if soltou || !so_opacidade || fechar || tocou.is_some() {
                self.firmar_simbolo();
            }
        }
        if let Some(s) = liso.filter(|_| !self.camada_bloqueada(c)) {
            self.firmar_simbolo();
            self.estrutura(self.agora, |p| p.camadas[c].tween.as_mut().unwrap().suavidade = [60, 30][s]);
        }
        if !fechar && tocou.is_none() {
            self.simbolos.janela = Some(Janela::Mais);
        }
        match tocou {
            Some("Keyframe vazio" | "Aparecer daqui") => self.sumir_ou_aparecer(),
            Some("Copiar movimento") => self.copiar_movimento(),
            Some("Colar movimento") => self.colar_movimento(),
            Some("Frames") if aparece.as_ref().is_some_and(|i| self.projeto.simbolo(i.simbolo).map_or(1, |s| s.duracao()) < 2) => {
                self.aviso_pendente = Some(t!("Este symbol tem um frame só. Toque em Editar por dentro para desenhar mais.").into());
            }
            Some("Frames") => self.simbolos.cartao = Some(Cartao::Frames),
            Some("Filtros") => self.simbolos.cartao = Some(Cartao::Filtros),
            Some("Forma") => self.simbolos.cartao = Some(Cartao::Forma),
            Some("Editar por dentro") => self.abrir_escolhido(),
            Some("Trocar symbol") => self.abrir_troca(),
            Some("Tamanho original") => self.mudar_e_firmar(|i| i.restaurar()),
            Some("Espelhar") => self.mudar_e_firmar(|i| i.sx = -i.sx),
            _ => {}
        }
    }

    // ------------------------------------------------------------ timeline

    /// Keyframe da camada embaixo do dedo.
    pub(super) fn chave_tween_no_ponto(&self, c: usize, x: f32, x_de: &impl Fn(f32) -> f32) -> Option<usize> {
        let v = &self.projeto.camadas.get(c)?.tween.as_ref()?.chaves;
        let d = |i: &usize| (x_de(v[*i].frame as f32) - x).abs();
        (0..v.len()).filter(|i| d(i) < ALCANCE).min_by(|a, b| d(a).total_cmp(&d(b)))
    }

    /// Toque na faixa da camada.
    pub(super) fn tocar_na_faixa(&mut self, c: usize, p: Pos2, x_de: &impl Fn(f32) -> f32) {
        let total = self.projeto.duracao() as f64;
        let era = self.tween_escolhida() && self.camada == c;
        let antes = self.instante();
        self.escolher_camada(c);
        match self.chave_tween_no_ponto(c, p.x, x_de) {
            Some(i) => {
                let f = self.projeto.camadas[c].tween.as_ref().unwrap().chaves[i].frame;
                self.ir_para_instante(f);
                if era && (antes - f).abs() < 1e-3 {
                    self.tw.balao = Some((f, pos2(x_de(f as f32), p.y - 22.0), self.agora));
                }
            }
            None => {
                let t = ((p.x - x_de(0.0)) / (x_de(1.0) - x_de(0.0))) as f64;
                self.ir_para_instante(if self.cam.ima || self.dentro_de_simbolo() { t.floor().min(total - 1.0) } else { t });
            }
        }
    }

    pub(super) fn pegar_chave_tween(&mut self, c: usize, i: usize) {
        self.firmar_simbolo();
        self.escolher_camada(c);
        self.tw.balao = None;
        if !self.camada_bloqueada(c) {
            self.tw.arrasto = Some(ArrastoChave { camada: c, i, base: self.projeto.camadas.clone(), total: self.projeto.duracao() as f64 });
        }
    }

    pub(super) fn com_chave_tween_na_mao(&self) -> bool {
        self.tw.arrasto.is_some()
    }

    /// Leva o keyframe embaixo do dedo. `frame` = o instante em que o dedo está.
    pub(super) fn seguir_chave_tween(&mut self, frame: Option<f64>, embaixo: bool) {
        let Some(a) = self.tw.arrasto.take() else { return };
        if let Some(f) = frame {
            // sempre a partir de como era: quem está preso nela não acumula arredondamento
            let mut t = a.base[a.camada].tween.clone().unwrap();
            let f = self.com_ima(f.max(0.0)).min(a.total - 1.0);
            let vizinhos = [a.i.checked_sub(1), Some(a.i + 1)].map(|k| k.and_then(|k| t.chaves.get(k)).map(|k| k.frame));
            let ficou = t.mover_chave(a.i, f, FOLGA_CHAVES);
            if (self.cam.ima || self.dentro_de_simbolo()) && ficou != f {
                let (lo, hi) = (vizinhos[0].map_or(0.0, |f| f.floor() + 1.0), vizinhos[1].map_or(f64::MAX, |f| f.ceil() - 1.0));
                if lo <= hi {
                    t.mover_chave(a.i, f.clamp(lo, hi), FOLGA_CHAVES);
                }
            }
            self.projeto.camadas[a.camada].tween = Some(t);
            self.recompor = true;
        }
        if embaixo {
            self.tw.arrasto = Some(a);
            return;
        }
        if self.projeto.camadas != a.base {
            let f = self.projeto.camadas[a.camada].tween.as_ref().unwrap().chaves[a.i].frame;
            let depois = self.projeto.camadas.clone();
            self.historico.registrar(clipbook_nucleo::Mudanca::Estrutura { antes: a.base, depois });
            self.mudou_estrutura(self.agora);
            self.ir_para_instante(f);
            self.aviso_pendente = Some(tf!("Keyframe no frame {}. O movimento se ajustou sozinho ao novo tempo.", no_frame(f)));
        }
    }

    /// A faixa da camada, como a timeline do Animate: cinza parado, roxo com seta andando, branco
    /// escondido, e uma bolinha por keyframe.
    pub(super) fn desenhar_faixa(&self, p: &Painter, linha: Rect, c: usize, x_de: &impl Fn(f32) -> f32) {
        let cam = &self.projeto.camadas[c];
        let Some(t) = &cam.tween else { return };
        let ativa = self.tween_escolhida() && c == self.camada;
        let total = self.projeto.duracao().max(1) as f64;
        let forca = if cam.visivel { 1.0 } else { 0.4 };
        let (y0, y1, meio) = (linha.min.y + 4.0, linha.max.y - 4.0, linha.center().y);
        let x = |f: f64| x_de(f as f32);
        let p = p.with_clip_rect(p.clip_rect().intersect(linha.expand2(vec2(0.0, 2.0))));
        let visivel = |a: f32, b: f32| b >= p.clip_rect().min.x && a <= p.clip_rect().max.x;
        let todo = Rect::from_min_max(pos2(x(t.chaves[0].frame), y0), pos2(x(total).max(x(t.chaves[0].frame) + 8.0), y1));
        p.rect_filled(todo, 5, CINZA.gamma_multiply(forca));
        let atual = if ativa { self.trecho_do_tween() } else { None };
        for (k, a) in t.chaves.iter().enumerate() {
            let b = t.chaves.get(k + 1);
            let (xa, xb) = (x(a.frame), x(b.map_or(total, |b| b.frame)));
            if !visivel(xa, xb) {
                continue;
            }
            let r = Rect::from_min_max(pos2(xa, y0), pos2(xb, y1));
            if a.vazio {
                p.rect_filled(r, 0, Color32::from_gray(0xEF).gamma_multiply(forca));
                p.line_segment([r.left_top(), r.left_bottom()], Stroke::new(1.0, Color32::from_black_alpha(60)));
            } else if a.tween.is_some() && b.is_some_and(|b| !b.vazio) {
                p.rect_filled(r, 0, if atual == Some(k) { LILAS_CLARO } else { LILAS }.gamma_multiply(forca));
                for q in [r.left_top(), r.right_top()] {
                    p.line_segment([q, q + vec2(0.0, r.height())], Stroke::new(1.0, Color32::from_black_alpha(60)));
                }
                if xb - xa > 24.0 {
                    p.line_segment([pos2(xa + 9.0, meio), pos2(xb - 12.0, meio)], Stroke::new(2.0, PRETO));
                    p.add(Shape::convex_polygon(vec![pos2(xb - 17.0, meio - 5.0), pos2(xb - 9.0, meio), pos2(xb - 17.0, meio + 5.0)], PRETO, Stroke::NONE));
                }
            }
        }
        // o retângulo vazio que fecha a faixa
        if todo.width() > 20.0 {
            p.rect_stroke(Rect::from_min_size(pos2(todo.max.x - 11.0, meio - 6.5), vec2(7.0, 13.0)), 0, Stroke::new(1.6, Color32::from_gray(0x22)), egui::StrokeKind::Inside);
        }
        // quem o leva, só no tempo em que vale
        let mut k = 0;
        while k < t.chaves.len() {
            let pai = t.chaves[k].i.pai;
            let fim = (k..t.chaves.len()).find(|&j| t.chaves[j].i.pai != pai).unwrap_or(t.chaves.len());
            if let Some(id) = pai {
                let (xa, xb) = (x(t.chaves[k].frame), x(t.chaves.get(fim).map_or(total, |b| b.frame)));
                faixa_presa(&p, xa, xb, y1, self.projeto.nome_do_sujeito(id).unwrap_or("outro"));
            }
            k = fim;
        }
        let agora = self.instante();
        for k in &t.chaves {
            let o = pos2(x(k.frame), meio);
            if !visivel(o.x - 12.0, o.x + 12.0) {
                continue;
            }
            if ativa && (k.frame - agora).abs() < 1e-3 {
                p.circle(o, 8.0, DESTAQUE, Stroke::new(2.5, PRETO));
            } else if k.vazio {
                p.circle(o, 6.5, Color32::from_gray(0xEF), Stroke::new(2.0, PRETO));
            } else {
                p.circle(o, 6.5, PRETO, Stroke::new(1.5, Color32::from_white_alpha(140)));
            }
        }
    }

    // ------------------------------------------------------------ roteiro de teste

    pub fn ver_tween_teste(&self) -> String {
        let v: Vec<String> = self
            .projeto
            .camadas
            .iter()
            .enumerate()
            .map(|(c, cam)| match &cam.tween {
                None => format!("{}{}", if c == self.camada { "*" } else { "" }, cam.nome),
                Some(t) => {
                    let k: Vec<String> = t.chaves.iter().map(|k| format!("{}:({:.0},{:.0}) {:.0}°{}{}{}", no_frame(k.frame), k.i.p[0], k.i.p[1], k.i.rot, if k.tween.is_some() { "" } else { t!(" parado") }, if k.vazio { t!(" vazio") } else { "" }, if k.i.pai.is_some() { t!(" preso") } else { "" })).collect();
                    format!("{}{} [{}] {} fps", if c == self.camada { "*" } else { "" }, cam.nome, k.join(" | "), t.suavidade)
                }
            })
            .collect();
        format!("instante {:.2} · {} · {}", self.instante() + 1.0, v.join(" / "), if self.tw.prendendo { "prendendo" } else if self.tw.grafico { "gráfico" } else { "" })
    }
}

/// "preso em X", embaixo da linha. O nome fica à vista enquanto a timeline rola.
pub(super) fn faixa_presa(p: &Painter, xa: f32, xb: f32, y: f32, nome: &str) {
    let area = p.clip_rect();
    let r = Rect::from_min_max(pos2(xa, y - 13.0), pos2(xb, y));
    if r.max.x < area.min.x || r.min.x > area.max.x {
        return;
    }
    p.rect_filled(r, 0, AZUL_PRESO);
    p.line_segment([r.left_top(), r.left_bottom()], Stroke::new(2.0, Color32::WHITE));
    let x = r.min.x.max(area.min.x) + 12.0;
    if r.max.x - x > 72.0 {
        p.with_clip_rect(area.intersect(r)).text(pos2(x, r.center().y), Align2::LEFT_CENTER, tf!("preso em {nome}", nome = nome), FontId::proportional(10.0), Color32::WHITE);
    }
}

/// Contorno de quem pode levar, ou de quem está sendo levado.
pub(super) fn contorno(p: &Painter, pts: Vec<Pos2>, cor: Color32) {
    p.add(Shape::closed_line(pts.clone(), Stroke::new(5.0, Color32::from_white_alpha(130))));
    p.add(Shape::closed_line(pts, Stroke::new(2.6, cor)));
}
