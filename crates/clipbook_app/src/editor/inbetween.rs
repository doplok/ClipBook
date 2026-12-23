//! Inbetween com caminho (só no Animador Avançado): escolher A e B, desenhar o caminho no
//! canvas, escolher os frames e a velocidade.
//!
//! Com o caminho aberto, o projeto já tem os frames criados (a timeline e a prévia mostram o
//! resultado de verdade). `antes` guarda as camadas para cancelar e para o desfazer.

use clipbook_nucleo::{
    adicionar_ponto, alternar_curva, andado, bezier, mais_perto, posicoes, trechos, Camada, Giro, Instancia, Lado, Movimento, Mudanca, PontoCaminho, MAX_FRAMES_MOVIMENTO, MAX_PONTOS,
};
use clipbook_render::{quadro, Folha};
use clipbook_nucleo::Retangulo;
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

use super::linhas::botao_compacto;
use super::simbolos::{menos_mais, segmento};
use super::Editor;
use crate::icones::{self, Icone};
use crate::tema::*;

const AZUL: Color32 = Color32::from_rgb(0x17, 0x69, 0xD2);
pub(super) const AZUL_CLARO: Color32 = Color32::from_rgb(0x4D, 0xA3, 0xFF);
const COR_A: [u8; 3] = [0xF0, 0x9A, 0x9A];
const COR_B: [u8; 3] = [0x86, 0xCF, 0xA0];
const CINZA: [u8; 3] = [0xB4, 0xB0, 0xA8];
const LARANJA: Color32 = Color32::from_rgb(0xE8, 0x57, 0x1A);

/// Voltas que se pode acrescentar ao giro.
const MAX_VOLTAS: u32 = 10;

type Curva = [f64; 4];
const CONSTANTE: Curva = [1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];
pub(super) const PRONTAS: [(&str, Curva, &str); 4] = [
    ("Constante", CONSTANTE, "A mesma velocidade do começo ao fim."),
    ("Acelera", [0.42, 0.0, 1.0, 1.0], "Começa devagar e vai ganhando velocidade."),
    ("Freia", [0.0, 0.0, 0.58, 1.0], "Começa rápido e vai parando."),
    ("Suave", [0.42, 0.0, 0.58, 1.0], "Devagar nas duas pontas, rápido no meio."),
];

/// O que o usuário muda no caminho (e o desfazer desta tela guarda).
#[derive(Clone, PartialEq)]
struct Ajuste {
    pontos: Vec<PontoCaminho>,
    velocidade: Curva,
    giro: Giro,
    /// O symbol aponta para onde o caminho vai, com uns graus a mais.
    seguir: bool,
    girar_mais: f64,
    encolher: bool,
    /// "Sua velocidade" está escolhida.
    sua: bool,
    /// Frames acrescentados aos que já existiam entre A e B.
    extra: u32,
}

enum Balao {
    /// Tocou na linha: trecho, t e lugar do ponto novo.
    Novo(usize, f64, [f64; 2]),
    Ponto(usize),
    /// Há desenhos no meio: quantos.
    Trocar(usize),
    /// A e B são o mesmo desenho: virar symbol para captar o giro?
    Symbol,
}

#[derive(Clone, Copy, PartialEq)]
enum Cartao {
    Giro,
    Velocidade,
}

enum Pegada {
    Ponto(usize, Pos2, [f64; 2]),
    Alca(usize, bool),
}

pub(super) struct Caminho {
    camada: usize,
    antes: Vec<Camada>,
    /// Células de A e B em `antes`.
    a: usize,
    b: usize,
    id: u64,
    /// Frames que já existiam entre A e B.
    existentes: u32,
    /// Frame da animação em que A aparece (o último, se for um loop).
    frame_a: u32,
    aj: Ajuste,
    passos: Vec<Ajuste>,
    /// Como estava ao pegar um ponto ou o gráfico.
    ao_pegar: Option<Ajuste>,
    escolhido: Option<usize>,
    balao: Option<Balao>,
    pegada: Option<Pegada>,
    previa: Option<f64>,
    cartao: Option<Cartao>,
    /// A e B são o mesmo symbol: entram giro, tamanho e formato.
    par: Option<(Instancia, Instancia)>,
    /// Giro e tamanho que A e B tinham antes de seguir a curva ou encolher.
    eram: Option<[[f64; 3]; 2]>,
    /// A e B são o mesmo desenho comum.
    iguais: bool,
    grafico: Option<usize>,
}

impl Caminho {
    fn meio(&self) -> u32 {
        self.existentes + self.aj.extra
    }
    fn frame_b(&self) -> u32 {
        self.frame_a + self.meio() + 1
    }
}

#[derive(Default)]
pub(super) enum Inbetween {
    #[default]
    Nada,
    /// A já foi escolhido (camada, frame); falta tocar no B.
    Escolher(usize, u32),
    /// O triângulo está num frame criado: editar o caminho dele ou fazer outro?
    Perguntar(u64, f64),
    /// O mesmo symbol está nos dois frames, junto com outras coisas: só a posição, ou dar uma
    /// camada só para ele? (camada, células A e B, symbol, caminho que já existia e se é para editá-lo)
    Oferecer(usize, usize, usize, u64, Option<(u64, bool)>),
    Caminho(Box<Caminho>),
}

impl Editor {
    pub(super) fn caminho_aberto(&self) -> bool {
        matches!(self.inbetween, Inbetween::Caminho(_))
    }

    /// Escolhendo o frame final ou com o caminho aberto: as ferramentas de desenho esperam.
    pub(super) fn inbetween_em_uso(&self) -> bool {
        matches!(self.inbetween, Inbetween::Escolher(..) | Inbetween::Oferecer(..) | Inbetween::Caminho(_))
    }

    pub(super) fn previa_do_caminho(&self) -> bool {
        matches!(&self.inbetween, Inbetween::Caminho(c) if c.previa.is_some())
    }

    /// Células A e B (camada, frame de A, frame de B), para marcar na timeline.
    pub(super) fn pontas_do_inbetween(&self) -> Option<(usize, u32, Option<u32>)> {
        match &self.inbetween {
            Inbetween::Escolher(c, f) => Some((*c, *f, None)),
            Inbetween::Caminho(c) => Some((c.camada, c.frame_a, Some(c.frame_b()))),
            _ => None,
        }
    }

    /// A estrutura mudou por outro caminho: a escolha de A não vale mais.
    pub(super) fn esquecer_escolha(&mut self) {
        if !self.caminho_aberto() {
            self.inbetween = Inbetween::Nada;
        }
    }

    // ------------------------------------------------------------ começar

    pub(super) fn tocar_inbetween(&mut self) {
        self.confirmar_selecao();
        self.soltar_simbolo();
        if !matches!(self.inbetween, Inbetween::Nada) {
            self.cancelar_inbetween();
            return;
        }
        let (c, f) = (self.camada, self.frame);
        let cam = &self.projeto.camadas[c];
        let Some(i) = self.celula_atual().filter(|&i| cam.celulas[i].tem_conteudo()) else {
            self.aviso_pendente = Some(t!("Deixe o triângulo num frame com desenho: ele é o começo do movimento.").into());
            return;
        };
        if !cam.visivel {
            self.aviso_pendente = Some(tf!("A camada {} está escondida", cam.nome));
            return;
        }
        let movimento = cam.celulas[i].movimento.filter(|&m| cam.movimento(m).is_some());
        if self.camada_bloqueada(c) {
            return;
        }
        self.tocando = false;
        self.abrir_linhas(true);
        self.linhas.sair_de_selecionar();
        self.audio_sel = usize::MAX;
        if let Some(m) = movimento {
            self.inbetween = Inbetween::Perguntar(m, self.agora);
            return;
        }
        self.inbetween = Inbetween::Escolher(c, f);
        self.aviso_pendente = Some(t!("Agora toque no frame final, na mesma camada").into());
    }

    /// Tocou num frame da timeline enquanto escolhia o final.
    pub(super) fn escolher_final(&mut self, camada: usize, frame: u32) {
        let Inbetween::Escolher(c, fa) = self.inbetween else { return };
        let cam = &self.projeto.camadas[c];
        let (ia, ib) = (cam.celula_no_frame(fa), cam.celula_no_frame(frame));
        let aviso = match (ia, ib) {
            _ if camada != c => t!("O frame final tem que estar na mesma camada."),
            (Some(a), Some(b)) if cam.celulas[b].tem_conteudo() => match cam.pontas(a, b) {
                Some((a, b)) => {
                    match self.symbol_acompanhado(c, a, b) {
                        Some(id) => self.inbetween = Inbetween::Oferecer(c, a, b, id, None),
                        None => self.abrir_caminho(c, a, b, None),
                    }
                    return;
                }
                None => t!("Esse é o frame inicial. Toque em outro."),
            },
            _ => t!("Esse frame está vazio. Toque num frame com desenho."),
        };
        self.aviso_pendente = Some(aviso.into());
    }

    /// O symbol que está em A e em B, quando há mais coisas nesses frames.
    fn symbol_acompanhado(&self, camada: usize, a: usize, b: usize) -> Option<u64> {
        if self.projeto.par_de_simbolos(camada, a, b).is_some() {
            return None;
        }
        let c = &self.projeto.camadas[camada].celulas;
        let uma = |i: usize, id: u64| c[i].simbolos.iter().filter(|s| s.simbolo == id).count() == 1;
        c[a].simbolos.iter().map(|s| s.simbolo).find(|&id| uma(a, id) && uma(b, id))
    }

    #[allow(clippy::type_complexity)]
    fn oferecer(&mut self, ctx: &egui::Context, (camada, a, b, id, velho): (usize, usize, usize, u64, Option<(u64, bool)>)) {
        let nome = self.projeto.simbolo(id).map(|s| s.nome.clone()).unwrap_or_default();
        let mut resposta = None;
        self.linhas.lugares.balao = moldura(ctx, "inbetween_oferecer", self.area_canvas.center(), Align2::CENTER_CENTER, |ui| {
            ui.set_max_width(290.0);
            ui.label(tf!("{nome} divide o frame com outras coisas. Numa camada só dele, o Inbetween capta também giro, tamanho e formato.", nome = nome));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let so = ui.button(t!("Só a posição"));
                self.linhas.lugares.botoes.insert(t!("só a posição"), so.rect.center());
                let b = ui.add(cheio(t!("Camada só dele")));
                self.linhas.lugares.botoes.insert("arrumar", b.rect.center());
                if so.clicked() {
                    resposta = Some(false);
                } else if b.clicked() {
                    resposta = Some(true);
                }
            });
        });
        match resposta {
            None => {}
            Some(false) => self.abrir_caminho(camada, a, b, self.caminho_velho(camada, velho)),
            Some(true) => self.dar_camada(camada, a, b, id, &nome, velho),
        }
    }

    fn caminho_velho(&self, camada: usize, velho: Option<(u64, bool)>) -> Option<(Movimento, bool)> {
        velho.and_then(|(m, editar)| Some((self.projeto.camadas[camada].movimento(m)?.clone(), editar)))
    }

    fn dar_camada(&mut self, camada: usize, a: usize, b: usize, id: u64, nome: &str, velho: Option<(u64, bool)>) {
        if self.normais() >= super::camadas::MAX_CAMADAS {
            self.inbetween = Inbetween::Nada;
            self.aviso_pendente = Some(tf!("Limite de {} camadas", super::camadas::MAX_CAMADAS));
            return;
        }
        let cam = &self.projeto.camadas[camada];
        let (fa, fb) = (cam.inicio_da_celula(a + 1) - 1, cam.inicio_da_celula(b));
        let mut nova = camada;
        self.estrutura(self.agora, |p| nova = p.simbolo_para_camada(camada, id, nome));
        self.camada = nova;
        let cam = &self.projeto.camadas[nova];
        if let Some((a, b)) = cam.celula_no_frame(fa).zip(cam.celula_no_frame(fb)).and_then(|(a, b)| cam.pontas(a, b)) {
            let velho = self.caminho_velho(nova, velho);
            self.abrir_caminho(nova, a, b, velho);
        }
    }

    /// Sai do caminho e troca o desenho de A e B por um symbol, pronto para girar em B.
    fn iguais_viram_symbol(&mut self) {
        let Inbetween::Caminho(c) = &self.inbetween else { return };
        let (camada, a, b) = (c.camada, c.a, c.b);
        self.cancelar_inbetween();
        let fb = self.projeto.camadas[camada].inicio_da_celula(b);
        let nome = self.projeto.nome_livre("Symbol");
        self.historico.tudo(&mut self.projeto, |p| p.iguais_para_simbolo(camada, a, b, &nome));
        self.inbetween = Inbetween::Nada;
        self.mudou_estrutura(self.agora);
        self.camada = camada;
        self.ir_para(fb);
        self.escolher_simbolo(0);
        self.aviso_pendente = Some(t!("Agora gire ou aumente este frame. Depois, toque no Inbetween de novo.").into());
    }

    /// Reabre o caminho 1 da camada e aceita a camada só dele. Devolve o giro que ficou.
    #[cfg(test)]
    pub(super) fn reabrir_para_teste(&mut self) -> Giro {
        let id = self.projeto.camadas[self.camada].movimentos[0].id;
        self.reabrir_caminho(id, true);
        let Inbetween::Oferecer(c, a, b, s, v) = self.inbetween else { panic!("devia perguntar") };
        self.dar_camada(c, a, b, s, "Robô", v);
        let Inbetween::Caminho(c) = &self.inbetween else { panic!("devia abrir") };
        c.aj.giro
    }

    #[cfg(test)]
    pub(super) fn iguais_para_teste(&mut self) {
        assert!(matches!(&self.inbetween, Inbetween::Caminho(c) if c.iguais));
        self.iguais_viram_symbol();
    }

    fn reabrir_caminho(&mut self, id: u64, editar: bool) {
        self.inbetween = Inbetween::Nada;
        let cam = &self.projeto.camadas[self.camada];
        let (Some((a, b)), Some(m)) = (cam.pontas_do_movimento(id), cam.movimento(id).cloned()) else {
            self.aviso_pendente = Some(t!("O frame inicial ou o final deste caminho não existe mais.").into());
            return;
        };
        // A ou B ganhou outra coisa depois: refazer como está perderia o giro sem avisar
        match self.symbol_acompanhado(self.camada, a, b) {
            Some(s) => self.inbetween = Inbetween::Oferecer(self.camada, a, b, s, Some((id, editar))),
            None => self.abrir_caminho(self.camada, a, b, Some((m, editar))),
        }
    }

    fn abrir_caminho(&mut self, camada: usize, a: usize, b: usize, velho: Option<(Movimento, bool)>) {
        self.inbetween = Inbetween::Nada;
        let Some((pa, pb)) = self.projeto.pontas_do_caminho(camada, a, b) else {
            self.aviso_pendente = Some(t!("O frame inicial e o final precisam ter desenho.").into());
            return;
        };
        let id = match &velho {
            Some((m, _)) => m.id,
            None => self.projeto.novo_id(),
        };
        let reta = || vec![PontoCaminho::em(pa), PontoCaminho::em(pb)];
        let par = self.projeto.par_de_simbolos(camada, a, b);
        let eram = velho.as_ref().zip(par.as_ref()).and_then(|((m, _), (x, y))| m.antes_de_hoje(x, y));
        let Movimento { mut pontos, velocidade, giro, seguir, girar_mais, encolher, .. } = match velho {
            Some((m, true)) if m.pontos.len() >= 2 => m,
            _ => Movimento { pontos: reta(), velocidade: CONSTANTE, ..Movimento::vazio() },
        };
        // se A ou B mudaram de lugar depois, as pontas vão junto
        (pontos[0].p, pontos.last_mut().unwrap().p) = (pa, pb);
        let cam = &self.projeto.camadas[camada];
        let existentes = cam.frames_entre(a, b);
        let frame_a = cam.inicio_da_celula(a + 1) - 1;
        let tem_par = par.is_some();
        let iguais = !tem_par && self.projeto.desenhos_iguais(camada, a, b);
        let sua = !PRONTAS.iter().any(|p| p.1 == velocidade);
        self.camada = camada;
        (self.painel_aberto, self.painel_camadas, self.painel_onion, self.seletor_cor) = (false, false, false, None);
        self.inbetween = Inbetween::Caminho(Box::new(Caminho {
            camada,
            antes: self.projeto.camadas.clone(),
            a,
            b,
            id,
            existentes,
            frame_a,
            aj: Ajuste { pontos, velocidade, giro, seguir, girar_mais, encolher, sua, extra: if existentes == 0 { 3 } else { 0 } },
            passos: Vec::new(),
            ao_pegar: None,
            escolhido: None,
            balao: None,
            pegada: None,
            previa: None,
            cartao: None,
            par,
            eram,
            iguais,
            grafico: None,
        }));
        self.ir_para(frame_a);
        self.aplicar_caminho();
        let dica = if tem_par { t!("Mesmo symbol: giro, tamanho e formato entram juntos") } else { t!("Toque na linha para criar um ponto") };
        self.aviso_pendente = Some(dica.into());
    }

    /// Refaz os frames criados a partir das camadas de antes.
    fn aplicar_caminho(&mut self) {
        let Inbetween::Caminho(c) = &self.inbetween else { return };
        let aj = c.aj.clone();
        let m = Movimento { id: c.id, pontos: aj.pontos, velocidade: aj.velocidade, giro: aj.giro, seguir: aj.seguir, girar_mais: aj.girar_mais, encolher: aj.encolher, antes: c.eram };
        self.recompor |= c.par.is_some();
        self.projeto.camadas[c.camada] = c.antes[c.camada].clone();
        self.projeto.criar_movimento(c.camada, c.a, c.b, m, c.meio());
        self.linhas.estrutura_mudou();
        self.frame = self.frame.min(self.projeto.duracao() - 1);
    }

    /// Muda o caminho num passo só do desfazer desta tela.
    fn ajustar(&mut self, f: impl FnOnce(&mut Ajuste)) {
        let Inbetween::Caminho(c) = &mut self.inbetween else { return };
        let antes = c.aj.clone();
        f(&mut c.aj);
        if c.aj != antes {
            c.passos.push(antes);
        }
        self.parar_previa();
        self.aplicar_caminho();
    }

    fn parar_previa(&mut self) {
        let Inbetween::Caminho(c) = &mut self.inbetween else { return };
        if c.previa.take().is_some() {
            self.frame = c.frame_a;
            self.recompor = true;
        }
    }

    // ------------------------------------------------------------ terminar

    /// Volta tudo como estava antes de abrir o caminho (ou de escolher A).
    /// O balão, o ponto escolhido ou o cartão do caminho. `true` = fechou alguma coisa.
    pub(super) fn fechar_do_caminho(&mut self) -> bool {
        let Inbetween::Caminho(c) = &mut self.inbetween else { return false };
        c.balao.take().is_some() || c.cartao.take().is_some() || c.escolhido.take().is_some()
    }

    pub(super) fn cancelar_inbetween(&mut self) {
        if let Inbetween::Caminho(c) = std::mem::take(&mut self.inbetween) {
            self.projeto.camadas = c.antes;
            self.linhas.estrutura_mudou();
            self.ir_para(c.frame_a);
        }
    }

    fn pronto_caminho(&mut self, trocar: bool) {
        self.parar_previa();
        let Inbetween::Caminho(c) = &mut self.inbetween else { return };
        let n = c.antes[c.camada].desenhos_entre(c.a, c.b);
        if n > 0 && !trocar {
            c.cartao = None;
            c.balao = Some(Balao::Trocar(n));
            return;
        }
        let Inbetween::Caminho(c) = std::mem::take(&mut self.inbetween) else { return };
        let n = c.meio();
        let depois = self.projeto.camadas.clone();
        if depois != c.antes {
            self.historico.registrar(Mudanca::Estrutura { antes: c.antes, depois });
            self.mudou_estrutura(self.agora);
        }
        self.ir_para(c.frame_a);
        self.aviso_pendente = Some(if n == 1 { t!("1 frame criado").into() } else { tf!("{n} frames criados", n = n) });
    }

    /// Roda `f` com as camadas de antes do caminho (para salvar sem os frames ainda não aceitos).
    pub(super) fn sem_o_caminho<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let Inbetween::Caminho(c) = &self.inbetween else { return f(self) };
        let agora = std::mem::replace(&mut self.projeto.camadas, c.antes.clone());
        let r = f(self);
        self.projeto.camadas = agora;
        r
    }

    /// Desfazer com o caminho aberto: volta o último ajuste. `true` = foi com ele.
    pub(super) fn desfazer_caminho(&mut self) -> bool {
        match &mut self.inbetween {
            Inbetween::Nada => return false,
            Inbetween::Caminho(c) => {
                c.pegada = None;
                c.balao = None;
                c.escolhido = None;
                let Some(aj) = c.passos.pop() else {
                    self.aviso_pendente = Some(t!("Para sair sem mudar nada, toque em Cancelar.").into());
                    return true;
                };
                c.aj = aj;
                self.parar_previa();
                self.aplicar_caminho();
            }
            _ => self.inbetween = Inbetween::Nada,
        }
        true
    }

    pub(super) fn caminho_tem_passos(&self) -> bool {
        matches!(&self.inbetween, Inbetween::Caminho(c) if !c.passos.is_empty())
    }

    // ------------------------------------------------------------ prévia

    pub(super) fn avancar_previa(&mut self, ctx: &egui::Context) {
        let Inbetween::Caminho(c) = &self.inbetween else { return };
        let Some(t0) = c.previa else { return };
        // repete, parando um pouquinho no B
        let n = c.meio() + 2;
        let fps = self.projeto.fps.max(1) as f64;
        let k = ((self.agora - t0) * fps) as u64 % (n as u64 + (fps / 3.0).ceil() as u64);
        let f = c.frame_a + (k as u32).min(n - 1);
        if f != self.frame {
            self.frame = f;
            self.recompor = true;
        }
        ctx.request_repaint();
    }

    /// Enquanto se mexe no caminho, o canvas mostra A em rosa e B em verde (e os frames criados
    /// de um symbol em cinza claro).
    /// Devolve (camada, onde eles estão, a cor de cada ponto).
    pub(super) fn fantasmas(&self) -> Option<(usize, Retangulo, impl Fn(i32, i32, [u8; 4]) -> [u8; 4] + '_)> {
        let Inbetween::Caminho(c) = &self.inbetween else { return None };
        if c.previa.is_some() {
            return None;
        }
        let pega = |i: usize| c.antes[c.camada].celulas[i].imagem().and_then(|(id, d)| Some((self.projeto.desenhos.get(&id)?, d)));
        let (a, b) = (pega(c.a), pega(c.b));
        // as instâncias já transformadas: (folha, cor, força)
        let mut folhas: Vec<(Folha, [u8; 3], f32)> = Vec::new();
        let visto = self.pedaco.cena();
        let mut por = |camadas: &[Camada], i: usize, cor: [u8; 3], forca: f32| {
            let Some((cel, t)) = self.projeto.celula_viva_nas(camadas, c.camada, camadas[c.camada].inicio_da_celula(i) as f64) else { return };
            for s in &cel.simbolos {
                folhas.push((self.simbolos.cache.folha(&self.projeto, s, quadro(&self.projeto, s, t), 1.0, [visto.x0, visto.y0, visto.x1, visto.y1]), cor, forca * s.opacidade as f32));
            }
        };
        if c.par.is_some() {
            let cam = &self.projeto.camadas[c.camada];
            let criadas: Vec<usize> = (0..cam.celulas.len()).filter(|&i| cam.celulas[i].movimento == Some(c.id)).collect();
            // no máximo 8, espalhadas
            let n = criadas.len().min(8);
            for k in 0..n {
                por(&self.projeto.camadas, criadas[(2 * k + 1) * criadas.len() / (2 * n)], CINZA, 0.5);
            }
        }
        por(&c.antes, c.a, COR_A, 1.0);
        por(&c.antes, c.b, COR_B, 1.0);
        let de_desenho = [&a, &b].into_iter().flatten().filter_map(|(des, d)| Some(des.caixa()?.mover(*d)));
        let onde = de_desenho.chain(folhas.iter().map(|(f, ..)| Retangulo::novo(f.x, f.y, f.x + f.w, f.y + f.h))).fold(Retangulo::default(), |r, o| r.uniao(&o));
        Some((c.camada, onde, move |x, y, _: [u8; 4]| {
            let mut px = [0; 4];
            let mut por = |cor: [u8; 3], alfa: u8| {
                if alfa > 0 {
                    clipbook_nucleo::misturar(&mut px, [cor[0], cor[1], cor[2], alfa], 1.0);
                }
            };
            for (des, cor) in [(a, COR_A), (b, COR_B)] {
                if let Some((des, d)) = des {
                    por(cor, des.pixel(x - d[0], y - d[1])[3]);
                }
            }
            for (f, cor, forca) in &folhas {
                por(*cor, (f.alfa(x, y) as f32 * forca) as u8);
            }
            px
        }))
    }

    // ------------------------------------------------------------ canvas

    /// Dedo no canvas com o caminho aberto. `navegando` = dois dedos na tela.
    pub(super) fn usar_caminho(&mut self, ctx: &egui::Context, resp: &egui::Response, navegando: bool, para_canvas: &impl Fn(Pos2) -> Pos2, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        let Inbetween::Caminho(c) = &mut self.inbetween else { return };
        if navegando {
            // o arrasto virou gesto de zoom: o ponto volta para onde estava
            if let (Some(_), Some(aj)) = (c.pegada.take(), c.ao_pegar.take()) {
                c.aj = aj;
                self.aplicar_caminho();
            }
            return;
        }
        let tela = |p: [f64; 2]| para_tela([p[0] as f32, p[1] as f32]);
        let canvas = |p: Pos2| {
            let q = para_canvas(p);
            [q.x as f64, q.y as f64]
        };
        let ar = self.projeto.area();
        let ultimo = c.aj.pontos.len() - 1;
        let ponto_em = |c: &Caminho, m: Pos2| {
            let d = |i: &usize| tela(c.aj.pontos[*i].p).distance(m);
            (1..ultimo).filter(|i| d(i) < 24.0).min_by(|a, b| d(a).total_cmp(&d(b)))
        };
        if resp.drag_started() || resp.clicked() {
            if c.previa.is_some() {
                self.parar_previa();
                return;
            }
            c.balao = None;
        }
        if resp.drag_started() {
            let Some(m) = ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) else { return };
            let alca = c.escolhido.filter(|&i| i <= ultimo && !c.aj.pontos[i].reto()).and_then(|i| {
                let q = c.aj.pontos[i];
                let d = |v: [f64; 2]| tela([q.p[0] + v[0], q.p[1] + v[1]]).distance(m);
                let (e, s) = (d(q.e), d(q.s));
                // em cima do próprio ponto, quem vai é o ponto
                (e.min(s) < 24.0 && e.min(s) < tela(q.p).distance(m)).then_some(Pegada::Alca(i, e < s))
            });
            c.pegada = alca.or_else(|| ponto_em(c, m).map(|i| Pegada::Ponto(i, m, c.aj.pontos[i].p)));
            if c.pegada.is_some() {
                c.ao_pegar = Some(c.aj.clone());
            }
            if let Some(Pegada::Ponto(i, ..)) = c.pegada {
                c.escolhido = Some(i);
            }
        }
        if let (Some(pg), Some(m)) = (&c.pegada, resp.interact_pointer_pos()) {
            match *pg {
                Pegada::Ponto(i, m0, p0) => {
                    let (a, b) = (canvas(m0), canvas(m));
                    c.aj.pontos[i].p = [(p0[0] + b[0] - a[0]).clamp(ar.x0 as f64, ar.x1 as f64), (p0[1] + b[1] - a[1]).clamp(ar.y0 as f64, ar.y1 as f64)];
                }
                Pegada::Alca(i, entrada) => c.aj.pontos[i].puxar_alca(entrada, canvas(m)),
            }
            self.aplicar_caminho();
        }
        let Inbetween::Caminho(c) = &mut self.inbetween else { return };
        if c.pegada.is_some() && !resp.dragged() {
            c.pegada = None;
            if let Some(aj) = c.ao_pegar.take().filter(|a| *a != c.aj) {
                c.passos.push(aj);
            }
        }
        if resp.clicked() {
            let Some(m) = resp.interact_pointer_pos() else { return };
            c.escolhido = ponto_em(c, m);
            if let Some(i) = c.escolhido {
                c.balao = Some(Balao::Ponto(i));
                return;
            }
            let (_, i, t, p) = mais_perto(&c.aj.pontos, canvas(m));
            if tela(p).distance(m) < 26.0 {
                c.balao = Some(Balao::Novo(i, t, p));
            }
        }
    }

    pub(super) fn desenhar_caminho(&mut self, p: &egui::Painter, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        let Inbetween::Caminho(c) = &self.inbetween else { return };
        let tela = |p: [f64; 2]| para_tela([p[0] as f32, p[1] as f32]);
        let pts = &c.aj.pontos;
        let mut linha: Vec<Pos2> = Vec::new();
        for s in trechos(pts) {
            linha.extend((0..=48).map(|k| tela(bezier(&s, k as f64 / 48.0))));
        }
        p.add(Shape::line(linha.clone(), Stroke::new(7.0, Color32::from_white_alpha(205))));
        p.add(Shape::line(linha, Stroke::new(3.2, LARANJA)));
        // um ponto branco por frame
        let pos = posicoes(pts, &c.aj.velocidade, c.meio());
        for q in &pos[1..pos.len() - 1] {
            p.circle(tela(*q), 4.0, Color32::WHITE, Stroke::new(2.0, LARANJA));
        }
        self.linhas.lugares.pontos = pts.iter().map(|q| tela(q.p)).collect();
        self.linhas.lugares.alcas.clear();
        let ultimo = pts.len() - 1;
        for (i, q) in pts.iter().enumerate() {
            let o = tela(q.p);
            let escolhido = c.escolhido == Some(i);
            if i == 0 || i == ultimo {
                p.rect_filled(Rect::from_center_size(o, vec2(19.0, 19.0)), 5, AZUL);
                p.text(o, Align2::CENTER_CENTER, if i == 0 { "A" } else { "B" }, FontId::proportional(13.5), Color32::WHITE);
                continue;
            }
            if escolhido && !q.reto() {
                for v in [q.e, q.s] {
                    let a = tela([q.p[0] + v[0], q.p[1] + v[1]]);
                    self.linhas.lugares.alcas.push(a);
                    p.line_segment([o, a], Stroke::new(2.2, AZUL));
                    p.circle(a, 7.0, Color32::WHITE, Stroke::new(2.6, AZUL));
                }
            }
            p.circle(o, 9.0, if escolhido { AZUL } else { Color32::WHITE }, Stroke::new(3.0, AZUL));
        }
        if let Some(Balao::Novo(_, _, q)) = &c.balao {
            p.circle(tela(*q), 9.0, Color32::WHITE, Stroke::new(2.6, AZUL));
        }
    }

    // ------------------------------------------------------------ botões em volta

    /// A fileira das ferramentas vira Cancelar / Prévia / Pronto.
    pub(super) fn barra_caminho(&mut self, ui: &mut Ui) {
        let caminho = self.caminho_aberto();
        let tocando = self.previa_do_caminho();
        ui.horizontal_centered(|ui| {
            let botao = |ui: &mut Ui, texto: &str, cor: Color32, tinta: Color32| {
                let g = ui.painter().layout_no_wrap(crate::idioma::tr(&texto).to_string(), FontId::proportional(15.5), tinta);
                let (r, resp) = ui.allocate_exact_size(vec2((g.size().x + 30.0).max(84.0), 44.0), Sense::click());
                ui.painter().rect_filled(r, 22, cor);
                ui.painter().galley(r.center() - g.size() / 2.0, g, tinta);
                resp
            };
            if botao(ui, t!("Cancelar"), PAINEL_CLARO, TEXTO).clicked() {
                self.cancelar_inbetween();
            }
            if !caminho {
                ui.add_space(10.0);
                let dica = if matches!(self.inbetween, Inbetween::Oferecer(..)) { t!("Escolha como continuar") } else { t!("Toque no frame final") };
                ui.label(egui::RichText::new(dica).size(15.0).color(TEXTO_FRACO));
                return;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let pronto = botao(ui, t!("Pronto"), DESTAQUE, Color32::BLACK);
                self.linhas.lugares.pronto = pronto.rect.center();
                if pronto.clicked() {
                    self.pronto_caminho(false);
                }
                let previa = botao(ui, if tocando { t!("Parar") } else { t!("Prévia") }, PAINEL_CLARO, TEXTO);
                if previa.clicked() && tocando {
                    self.parar_previa();
                } else if previa.clicked() {
                    self.comecar_previa();
                }
            });
        });
    }

    fn comecar_previa(&mut self) {
        let agora = self.agora;
        if let Inbetween::Caminho(c) = &mut self.inbetween {
            (c.previa, c.balao, c.escolhido) = (Some(agora), None, None);
            self.recompor = true;
        }
    }

    /// Fileira de controles da timeline com o caminho aberto.
    pub(super) fn controles_caminho(&mut self, ui: &mut Ui) {
        let Inbetween::Caminho(c) = &mut self.inbetween else { return };
        ui.add_space(6.0);
        ui.label(egui::RichText::new(tf!("Frame {} até {}", c.frame_a + 1, c.frame_b() + 1)).size(15.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (cartao, icone, nome) in [(Cartao::Velocidade, Icone::Velocidade, t!("Velocidade")), (Cartao::Giro, Icone::Giro, t!("Giro"))] {
                if cartao == Cartao::Giro && c.par.is_none() && !c.iguais {
                    continue; // são coisas diferentes: só a posição
                }
                // do tamanho da palavra, que muda com a língua
                let g = ui.painter().layout_no_wrap(nome.to_string(), FontId::proportional(14.5), Color32::PLACEHOLDER);
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 45.0, 36.0), Sense::click());
                let ligado = c.cartao == Some(cartao);
                let tinta = if ligado { Color32::BLACK } else { TEXTO };
                ui.painter().rect_filled(r, 9, if ligado { DESTAQUE } else { PAINEL_CLARO });
                icones::desenhar(ui.painter(), icones::area(r.left_center() + vec2(19.0, 0.0), 20.0), icone, tinta);
                ui.painter().galley(r.left_center() + vec2(35.0, -g.size().y / 2.0), g, tinta);
                if cartao == Cartao::Velocidade {
                    self.linhas.lugares.velocidade = r.center();
                } else {
                    self.linhas.lugares.botoes.insert("giro", r.center());
                }
                if resp.clicked() && cartao == Cartao::Giro && c.iguais {
                    c.cartao = None;
                    c.balao = Some(Balao::Symbol);
                } else if resp.clicked() {
                    c.cartao = (!ligado).then_some(cartao);
                    c.balao = None;
                }
            }
        });
    }

    /// Balões, canto dos frames e cartão de velocidade, por cima de tudo.
    pub(super) fn janelas_inbetween(&mut self, ctx: &egui::Context) {
        if let Inbetween::Perguntar(id, desde) = self.inbetween {
            return self.perguntar_caminho(ctx, id, desde);
        }
        if let Inbetween::Oferecer(c, a, b, m, v) = self.inbetween {
            return self.oferecer(ctx, (c, a, b, m, v));
        }
        let Inbetween::Caminho(c) = &self.inbetween else { return };
        let topo_cartao = match c.cartao {
            Some(Cartao::Velocidade) => self.cartao_velocidade(ctx),
            Some(Cartao::Giro) => self.cartao_giro(ctx),
            None => f32::INFINITY,
        };
        self.canto_dos_frames(ctx, topo_cartao);
        self.balao_do_caminho(ctx);
    }

    fn perguntar_caminho(&mut self, ctx: &egui::Context, id: u64, desde: f64) {
        let onde = self.linhas.lugares.inbetween + vec2(0.0, -26.0);
        let mut escolha = None;
        let r = moldura(ctx, "inbetween_pergunta", onde, Align2::CENTER_BOTTOM, |ui| {
            ui.horizontal(|ui| {
                if ui.add(cheio(t!("Editar caminho"))).clicked() {
                    escolha = Some(true);
                }
                if ui.button(t!("Novo caminho")).clicked() {
                    escolha = Some(false);
                }
            });
        });
        self.linhas.lugares.balao = r;
        let fora = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p)));
        if let Some(editar) = escolha {
            self.reabrir_caminho(id, editar);
        } else if (fora && self.agora - desde > 0.2) || self.tocando {
            self.inbetween = Inbetween::Nada;
        }
    }

    fn canto_dos_frames(&mut self, ctx: &egui::Context, topo_cartao: f32) {
        let Inbetween::Caminho(c) = &self.inbetween else { return };
        let (base, extra) = (c.existentes, c.aj.extra);
        let onde = pos2(self.area_canvas.min.x + 8.0, self.area_canvas.max.y.min(topo_cartao) - 8.0);
        let mut novo = extra;
        self.linhas.lugares.canto = moldura(ctx, "inbetween_frames", onde, Align2::LEFT_BOTTOM, |ui| {
            ui.horizontal(|ui| {
                let opcao = |ui: &mut Ui, texto: String, ligado: bool| {
                    let t = egui::RichText::new(texto).color(if ligado { Color32::BLACK } else { TEXTO });
                    ui.add(egui::Button::new(t).fill(if ligado { DESTAQUE } else { PAINEL_CLARO })).clicked()
                };
                if base > 0 && opcao(ui, if base == 1 { t!("Usar o frame").into() } else { tf!("Usar os {base} frames", base = base) }, extra == 0) {
                    novo = 0;
                }
                if opcao(ui, if base == 0 { t!("Criar frames").into() } else { t!("Adicionar").into() }, extra > 0) && extra == 0 {
                    novo = 3;
                }
                if extra > 0 {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let passo = |ui: &mut Ui, texto: &str, pode: bool| ui.add_enabled(pode, egui::Button::new(egui::RichText::new(texto).size(17.0)).min_size(vec2(34.0, 0.0))).clicked();
                    if passo(ui, "−", extra > 1) {
                        novo = extra - 1;
                    }
                    ui.add_sized([34.0, 20.0], egui::Label::new(egui::RichText::new(format!("+{extra}")).strong()).selectable(false));
                    if passo(ui, "+", extra < MAX_FRAMES_MOVIMENTO) {
                        novo = extra + 1;
                    }
                }
            });
        });
        if novo != extra {
            self.ajustar(|a| a.extra = novo);
        }
    }

    fn balao_do_caminho(&mut self, ctx: &egui::Context) {
        enum Toque {
            Adicionar(usize, f64),
            Curva(usize),
            Tirar(usize),
            Voltar,
            Trocar,
            Symbol,
        }
        let Inbetween::Caminho(c) = &self.inbetween else { return };
        let area = self.area_canvas;
        let mut toque = None;
        self.linhas.lugares.balao = match &c.balao {
            None => return,
            Some(Balao::Novo(i, t, p)) => {
                self.balao_em(ctx, *p, |ui| {
                    if ui.add(cheio(t!("+ Adicionar ponto"))).clicked() {
                        toque = Some(Toque::Adicionar(*i, *t));
                    }
                })
            }
            Some(Balao::Ponto(i)) => {
                let q = c.aj.pontos[*i];
                self.balao_em(ctx, q.p, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button(if q.reto() { t!("Curvar") } else { t!("Deixar reto") }).clicked() {
                            toque = Some(Toque::Curva(*i));
                        }
                        if ui.button(t!("Apagar")).clicked() {
                            toque = Some(Toque::Tirar(*i));
                        }
                    });
                })
            }
            Some(Balao::Symbol) => moldura(ctx, "inbetween_symbol", area.center(), Align2::CENTER_CENTER, |ui| {
                ui.set_max_width(280.0);
                ui.label(t!("A e B são o mesmo desenho. Como symbol, o Inbetween capta também giro, tamanho e formato."));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(t!("Só a posição")).clicked() {
                        toque = Some(Toque::Voltar);
                    }
                    let b = ui.add(cheio(t!("Criar symbol")));
                    self.linhas.lugares.botoes.insert("arrumar", b.rect.center());
                    if b.clicked() {
                        toque = Some(Toque::Symbol);
                    }
                });
            }),
            Some(Balao::Trocar(n)) => {
                let texto = if *n == 1 {
                    t!("Já existe 1 desenho entre A e B. Trocar pelos frames do movimento?").to_string()
                } else {
                    tf!("Já existem {n} desenhos entre A e B. Trocar pelos frames do movimento?", n = n)
                };
                moldura(ctx, "inbetween_trocar", area.center(), Align2::CENTER_CENTER, |ui| {
                    ui.set_max_width(270.0);
                    ui.label(texto);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(t!("Voltar")).clicked() {
                            toque = Some(Toque::Voltar);
                        }
                        if ui.add(cheio(t!("Trocar"))).clicked() {
                            toque = Some(Toque::Trocar);
                        }
                    });
                })
            }
        };
        let Some(toque) = toque else { return };
        let Inbetween::Caminho(c) = &mut self.inbetween else { return };
        c.balao = None;
        match toque {
            Toque::Adicionar(..) if c.aj.pontos.len() >= MAX_PONTOS + 2 => {
                self.aviso_pendente = Some(tf!("Limite de {n} pontos no caminho.", n = MAX_PONTOS));
            }
            Toque::Adicionar(i, t) => {
                c.escolhido = Some(i + 1);
                self.ajustar(|a| {
                    adicionar_ponto(&mut a.pontos, i, t);
                });
                self.aviso_pendente = Some(t!("Arraste o ponto. As alças azuis mudam a curva.").into());
            }
            Toque::Curva(i) => self.ajustar(|a| alternar_curva(&mut a.pontos, i)),
            Toque::Tirar(i) => {
                c.escolhido = None;
                self.ajustar(|a| {
                    a.pontos.remove(i);
                });
            }
            Toque::Voltar => {}
            Toque::Trocar => self.pronto_caminho(true),
            Toque::Symbol => self.iguais_viram_symbol(),
        }
    }

    /// Balão logo acima de um lugar do canvas (ou abaixo, se não couber).
    fn balao_em(&self, ctx: &egui::Context, p: [f64; 2], conteudo: impl FnOnce(&mut Ui)) -> Rect {
        let area = self.area_canvas;
        let o = self.canvas_para_tela([p[0] as f32, p[1] as f32]);
        let acima = o.y - 80.0 > area.min.y;
        let (onde, pivo) = if acima { (o - vec2(0.0, 22.0), Align2::CENTER_BOTTOM) } else { (o + vec2(0.0, 22.0), Align2::CENTER_TOP) };
        moldura(ctx, "inbetween_balao", onde, pivo, conteudo)
    }

    // ------------------------------------------------------------ velocidade

    /// Cartão no meio, por cima da timeline. Devolve o topo dele.
    fn cartao_velocidade(&mut self, ctx: &egui::Context) -> f32 {
        let tela = ctx.content_rect();
        let Inbetween::Caminho(c) = &mut self.inbetween else { return f32::INFINITY };
        let meio = c.meio();
        let (mut novo, mut fechar) = (None, false);
        let onde = pos2(tela.center().x, tela.max.y - 10.0);
        let r = moldura(ctx, "inbetween_velocidade", onde, Align2::CENTER_BOTTOM, |ui| {
            let largura = (tela.width() - 48.0).min(344.0);
            ui.set_width(largura);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(t!("Velocidade")).strong().size(16.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ok = ui.add(cheio(t!("OK")));
                    self.linhas.lugares.ok = ok.rect.center();
                    fechar = ok.clicked();
                });
            });
            // ensaio: a bolinha anda como o desenho vai andar; um risquinho por frame
            let (r, _) = ui.allocate_exact_size(vec2(largura, 30.0), Sense::hover());
            let x_de = |f: f64| r.min.x + 14.0 + (r.width() - 28.0) * f as f32;
            let p = ui.painter();
            p.line_segment([pos2(x_de(0.0), r.center().y), pos2(x_de(1.0), r.center().y)], Stroke::new(3.0, DESATIVADO));
            for k in 0..=meio + 1 {
                p.circle_filled(pos2(x_de(andado(&c.aj.velocidade, k as f64 / (meio + 1) as f64)), r.center().y), 2.6, TEXTO_FRACO);
            }
            let t = (self.agora % 1.9 / 1.4).min(1.0);
            p.circle_filled(pos2(x_de(andado(&c.aj.velocidade, t)), r.center().y), 9.0, DESTAQUE);
            ui.ctx().request_repaint();
            ui.horizontal(|ui| {
                let lado = 148.0;
                let pegou = c.grafico.is_some();
                let (v, _) = grafico_da_velocidade(ui, vec2(lado, lado), &c.aj.velocidade, &mut c.grafico, DESTAQUE);
                if !pegou && c.grafico.is_some() {
                    c.ao_pegar = Some(c.aj.clone());
                }
                novo = v.map(|v| (v, true, false));
                if pegou && c.grafico.is_none() {
                    if let Some(aj) = c.ao_pegar.take().filter(|a| *a != c.aj) {
                        c.passos.push(aj);
                    }
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let larg = ui.available_width();
                    let linha = |ui: &mut Ui, nome: &str, v: Option<&Curva>, ligado: bool| {
                        let (r, resp) = ui.allocate_exact_size(vec2(larg, 26.4), Sense::click());
                        let tinta = if ligado { Color32::BLACK } else { TEXTO };
                        ui.painter().rect_filled(r, 8, if ligado { DESTAQUE } else { PAINEL_CLARO });
                        let i = Rect::from_center_size(r.left_center() + vec2(17.0, 0.0), vec2(16.0, 16.0));
                        match v {
                            Some(v) => {
                                ui.painter().add(curva(v, i, 2.0, tinta));
                            }
                            None => icones::desenhar(ui.painter(), icones::area(i.center(), 18.0), Icone::Velocidade, tinta),
                        }
                        ui.painter().text(r.left_center() + vec2(32.0, 0.0), Align2::LEFT_CENTER, crate::idioma::tr(&nome), FontId::proportional(13.5), tinta);
                        resp.clicked()
                    };
                    for (nome, v, _) in &PRONTAS {
                        if linha(ui, nome, Some(v), !c.aj.sua && c.aj.velocidade == *v) {
                            novo = Some((*v, false, true));
                        }
                    }
                    if linha(ui, t!("Sua velocidade"), None, c.aj.sua) {
                        novo = Some((c.aj.velocidade, true, true));
                    }
                });
            });
            let frase = PRONTAS.iter().find(|p| !c.aj.sua && p.1 == c.aj.velocidade).map_or(t!("Puxe as bolinhas do gráfico para criar a sua."), |p| p.2);
            ui.label(egui::RichText::new(crate::idioma::tr(&frase)).size(13.0).color(TEXTO_FRACO));
        });
        if fechar {
            c.cartao = None;
        }
        match novo {
            Some((v, sua, true)) => self.ajustar(|a| (a.velocidade, a.sua) = (v, sua)),
            Some((v, sua, false)) => {
                // puxando o gráfico: o passo do desfazer entra ao soltar
                (c.aj.velocidade, c.aj.sua) = (v, sua);
                self.aplicar_caminho();
            }
            None => {}
        }
        self.linhas.lugares.cartao = r;
        r.min.y
    }

    /// Para que lado o symbol gira, quantas voltas, e o que o app captou entre A e B.
    fn cartao_giro(&mut self, ctx: &egui::Context) -> f32 {
        let tela = ctx.content_rect();
        let Inbetween::Caminho(c) = &mut self.inbetween else { return f32::INFINITY };
        let Some((a, b)) = &c.par else { return f32::INFINITY };
        let (mut a, mut b) = (a.clone(), b.clone());
        if let Some([p, q]) = c.eram {
            ((a.rot, a.sx, a.sy), (b.rot, b.sx, b.sy)) = ((p[0], p[1], p[2]), (q[0], q[1], q[2]));
        }
        let giro = c.aj.giro;
        let (seguir, girar_mais, encolher) = (c.aj.seguir, c.aj.girar_mais, c.aj.encolher);
        let (mut novo_seguir, mut novo_mais, mut novo_encolher) = (seguir, girar_mais, encolher);
        let (mut novo, mut fechar) = (giro, false);
        let difere = |x: f64, y: f64| (x - y).abs() > 1e-4;
        let mudou = [
            (t!("Posição"), difere(a.p[0], b.p[0]) || difere(a.p[1], b.p[1]) || c.aj.pontos.len() > 2),
            (t!("Giro"), seguir || giro.graus(a.rot, b.rot) != 0.0),
            (t!("Tamanho"), encolher || difere(a.sx, b.sx) || difere(a.sy, b.sy)),
            (crate::idioma::escolher("Formato", "Shape"), a.formato != b.formato),
            (t!("Inclinação"), difere(a.inc, b.inc)),
            (t!("Opacidade"), difere(a.opacidade as f64, b.opacidade as f64)),
            (t!("Cor"), a.cor != b.cor),
            (t!("Filtros"), a.filtros != b.filtros),
        ];
        let onde = pos2(tela.center().x, tela.max.y - 10.0);
        let r = moldura(ctx, "inbetween_giro", onde, Align2::CENTER_BOTTOM, |ui| {
            let largura = (tela.width() - 48.0).min(344.0);
            ui.set_width(largura);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(t!("Giro")).strong().size(16.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ok = ui.add(cheio(t!("OK")));
                    self.linhas.lugares.ok = ok.rect.center();
                    fechar = ok.clicked();
                });
            });
            ui.push_id("seguir", |ui| {
                if let Some(k) = segmento(ui, largura, &["Sempre reto", "Seguir a curva"], seguir as usize) {
                    novo_seguir = k == 1;
                }
            });
            super::menu::linha_alternar(ui, largura, t!("Diminuir no caminho"), &mut novo_encolher);
            if seguir {
                if let Some(d) = menos_mais(ui, largura, t!("Girar a mais"), &format!("{girar_mais:.0}°").replace('-', "−"), girar_mais > -180.0, girar_mais < 180.0) {
                    novo_mais = (girar_mais + d as f64 * 15.0).clamp(-180.0, 180.0);
                }
                ui.label(egui::RichText::new(t!("O symbol aponta para onde o caminho vai. Se ele foi desenhado virado para outro lado, acerte aqui.")).size(13.0).color(TEXTO_FRACO));
                etiquetas(ui, &mudou);
                return;
            }
            let lados = [Lado::Automatico, Lado::Horario, Lado::AntiHorario];
            if let Some(k) = segmento(ui, largura, &["Automático", "Horário", "Anti-horário"], lados.iter().position(|l| *l == giro.lado).unwrap_or(0)) {
                novo.lado = lados[k];
                novo.voltas = if lados[k] == Lado::Automatico { 0 } else { giro.voltas };
                // sem nada para girar, escolher um lado quer dizer uma volta
                if lados[k] != Lado::Automatico && novo.graus(a.rot, b.rot) == 0.0 {
                    novo.voltas = 1;
                }
            }
            if giro.lado == Lado::Automatico {
                ui.label(egui::RichText::new(t!("Vai pelo lado mais curto.")).size(13.5).color(TEXTO_FRACO));
            } else if let Some(d) = menos_mais(ui, largura, t!("Voltas a mais"), &giro.voltas.to_string(), giro.voltas > 0, giro.voltas < MAX_VOLTAS) {
                novo.voltas = giro.voltas.saturating_add_signed(d);
            }
            let g = giro.graus(a.rot, b.rot);
            ui.label(if g > 0.0 {
                tf!("Total de A até B: {:.0}° no sentido horário", g)
            } else if g < 0.0 {
                tf!("Total de A até B: {:.0}° no anti-horário", -g)
            } else {
                t!("Total de A até B: 0°").into()
            });
            etiquetas(ui, &mudou);
        });
        if fechar {
            c.cartao = None;
        }
        if (novo, novo_seguir, novo_mais, novo_encolher) != (giro, seguir, girar_mais, encolher) {
            self.ajustar(|a| (a.giro, a.seguir, a.girar_mais, a.encolher) = (novo, novo_seguir, novo_mais, novo_encolher));
        }
        self.linhas.lugares.cartao = r;
        r.min.y
    }

    /// Botão do Inbetween na fileira da timeline.
    pub(super) fn botao_inbetween(&mut self, ui: &mut Ui) {
        let pode = self.celula_atual().is_some_and(|i| self.projeto.camadas[self.camada].celulas[i].tem_conteudo());
        let r = botao_compacto(ui, Icone::Inbetween, pode, !matches!(self.inbetween, Inbetween::Nada)).on_hover_text(t!("Inbetween"));
        self.linhas.lugares.inbetween = r.rect.center();
        if r.clicked() {
            self.tocar_inbetween();
        }
    }

    /// Marca dos frames criados pelo Inbetween.
    pub(super) fn marca_inbetween(p: &egui::Painter, r: Rect) {
        p.rect_filled(r, 6, AZUL_CLARO.gamma_multiply(0.22));
        p.rect_filled(Rect::from_min_max(pos2(r.min.x, r.max.y - 5.0), r.max), CornerRadius { nw: 0, ne: 0, sw: 6, se: 6 }, AZUL_CLARO);
    }

    /// Letras A e B e os frames que podem ser o final.
    pub(super) fn marcar_pontas(&self, p: &egui::Painter, camada: usize, frame: u32, r: Rect) {
        let Some((c, a, b)) = self.pontas_do_inbetween().filter(|x| x.0 == camada) else { return };
        let letra = if frame == a { "A" } else if Some(frame) == b { "B" } else { "" };
        if !letra.is_empty() {
            let q = Rect::from_min_size(r.min + vec2(2.0, 2.0), vec2(15.0, 15.0));
            p.rect_stroke(r, 6, Stroke::new(2.5, AZUL_CLARO), StrokeKind::Inside);
            p.rect_filled(q, 4, AZUL);
            p.text(q.center(), Align2::CENTER_CENTER, letra, FontId::proportional(11.5), Color32::WHITE);
        } else if b.is_none() && self.projeto.camadas[c].celula_no_frame(frame).is_some_and(|i| self.projeto.camadas[c].celulas[i].tem_conteudo()) {
            p.rect_stroke(r, 6, Stroke::new(2.0, AZUL_CLARO.gamma_multiply(0.8)), StrokeKind::Inside);
        }
    }

    pub fn inbetween_teste(&self) -> String {
        match &self.inbetween {
            Inbetween::Nada => "nada".into(),
            Inbetween::Escolher(c, f) => format!("escolher camada {c} frame {f}"),
            Inbetween::Perguntar(id, _) => format!("perguntar {id}"),
            Inbetween::Oferecer(..) => "oferecer camada".into(),
            Inbetween::Caminho(c) => format!("caminho {}..{} pontos {} extra {}", c.frame_a + 1, c.frame_b() + 1, c.aj.pontos.len(), c.aj.extra),
        }
    }
}

/// Uma etiqueta por coisa que pode mudar de A para B: azul se muda.
fn etiquetas(ui: &mut Ui, mudou: &[(&str, bool)]) {
    ui.label(egui::RichText::new(t!("O que muda de A para B")).size(12.5).color(TEXTO_FRACO));
    ui.spacing_mut().interact_size.y = 24.0; // senão as linhas das etiquetas ficam longe
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
        for &(nome, sim) in mudou {
            let g = ui.painter().layout_no_wrap(crate::idioma::tr(&nome).to_string(), FontId::proportional(13.0), if sim { Color32::WHITE } else { TEXTO_FRACO });
            let (r, _) = ui.allocate_exact_size(g.size() + vec2(18.0, 9.0), Sense::hover());
            ui.painter().rect_filled(r, 12, if sim { AZUL } else { FUNDO });
            ui.painter().galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
        }
    });
}

pub(super) fn cheio(texto: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(texto.to_owned()).color(Color32::BLACK)).fill(DESTAQUE)
}

pub(super) fn moldura(ctx: &egui::Context, id: &str, onde: Pos2, pivo: Align2, conteudo: impl FnOnce(&mut Ui)) -> Rect {
    egui::Area::new(Id::unique(id.to_owned()))
        .fixed_pos(onde)
        .pivot(pivo)
        .constrain(true)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            egui::Frame::NONE.fill(PAINEL).corner_radius(14).inner_margin(8).stroke(Stroke::new(1.0, DESATIVADO)).show(ui, |ui| {
                ui.spacing_mut().button_padding = vec2(11.0, 9.0);
                ui.spacing_mut().item_spacing.x = 6.0;
                conteudo(ui);
            });
        })
        .response
        .rect
}

/// Gráfico da velocidade, com as duas bolinhas para puxar. `pega` = a que está na mão.
/// Devolve a curva nova, se mudou, e onde está a primeira bolinha.
pub(super) fn grafico_da_velocidade(ui: &mut Ui, tamanho: egui::Vec2, v: &Curva, pega: &mut Option<usize>, cor: Color32) -> (Option<Curva>, Pos2) {
    let (g, resp) = ui.allocate_exact_size(tamanho, Sense::click_and_drag());
    let q = Rect::from_min_max(g.min + vec2(12.0, 12.0), g.max - vec2(12.0, 14.0));
    let no = |x: f64, y: f64| pos2(q.min.x + q.width() * x as f32, q.max.y - q.height() * y as f32);
    let alcas = [no(v[0], v[1]), no(v[2], v[3])];
    let mut novo = None;
    if resp.drag_started() {
        let m = ui.input(|i| i.pointer.press_origin()).unwrap_or(g.center());
        let d = alcas.map(|a| a.distance(m));
        *pega = (d[0].min(d[1]) < 36.0).then_some(if d[0] <= d[1] { 0 } else { 2 });
    }
    if let (Some(k), Some(m)) = (*pega, resp.interact_pointer_pos()) {
        let mut v = *v;
        v[k] = (((m.x - q.min.x) / q.width()) as f64).clamp(0.0, 1.0);
        v[k + 1] = (((q.max.y - m.y) / q.height()) as f64).clamp(0.0, 1.0);
        novo = Some(v);
    }
    if !resp.dragged() {
        *pega = None;
    }
    let p = ui.painter();
    p.rect_filled(g, 10, FUNDO);
    p.line_segment([q.left_top(), q.left_bottom()], Stroke::new(1.5, DESATIVADO));
    p.line_segment([q.left_bottom(), q.right_bottom()], Stroke::new(1.5, DESATIVADO));
    p.extend(Shape::dashed_line(&[q.left_bottom(), q.right_top()], Stroke::new(1.0, DESATIVADO), 3.0, 4.0));
    p.add(curva(v, q, 3.2, cor));
    for (ponta, a) in [(q.left_bottom(), alcas[0]), (q.right_top(), alcas[1])] {
        p.line_segment([ponta, a], Stroke::new(2.0, AZUL_CLARO));
        p.circle(a, 7.0, Color32::WHITE, Stroke::new(2.8, AZUL_CLARO));
    }
    p.text(q.right_bottom() + vec2(0.0, 7.0), Align2::RIGHT_CENTER, t!("tempo"), FontId::proportional(10.0), TEXTO_FRACO);
    p.text(q.left_top() + vec2(3.0, -6.0), Align2::LEFT_CENTER, t!("caminho"), FontId::proportional(10.0), TEXTO_FRACO);
    (novo, alcas[0])
}

pub(super) fn curva(v: &Curva, r: Rect, largura: f32, cor: Color32) -> Shape {
    let s = [[0.0, 0.0], [v[0], v[1]], [v[2], v[3]], [1.0, 1.0]];
    let pts = (0..=32).map(|k| bezier(&s, k as f64 / 32.0)).map(|p| pos2(r.min.x + r.width() * p[0] as f32, r.max.y - r.height() * p[1] as f32)).collect();
    Shape::line(pts, Stroke::new(largura, cor))
}

#[cfg(test)]
mod testes {
    use super::*;
    use clipbook_nucleo::{Celula, Desenho, Projeto};

    /// Camada 0 com A no frame 1, 3 vazios (um com desenho, se `cheio`) e B no frame 5.
    fn editor(nome: &str, cheio: bool) -> Editor {
        let dir = std::env::temp_dir().join(format!("clipbook_inb_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut p = Projeto::novo("t", 64, 32, 12); p.garantir_background();
        p.nova_camada();
        let mut ponto = |x: i32| {
            let mut d = Desenho::vazio(64, 32);
            d.por(x, 10, [0, 0, 0, 255]);
            p.adicionar_desenho(d)
        };
        let (a, m, b) = (ponto(4), ponto(30), ponto(44));
        let meio = if cheio { Celula::com(m, 1) } else { Celula::vazia(1) };
        p.camadas[1].celulas = vec![Celula::com(a, 1), Celula::vazia(1), meio, Celula::vazia(1), Celula::com(b, 1)];
        let mut ed = Editor::new(p, dir.join("projetos").join("t"));
        ed.layout = crate::configuracoes::Layout::Avancado;
        ed.camada = 1;
        ed
    }

    fn lugares(ed: &Editor) -> Vec<i32> {
        ed.projeto.camadas[1].celulas.iter().map(|c| c.desloc[0]).collect()
    }

    #[test]
    fn usar_adicionar_cancelar_e_desfazer() {
        let mut ed = editor("fluxo", false);
        let antes = ed.projeto.camadas.clone();
        // começa pelo B: o app troca
        ed.frame = 4;
        ed.tocar_inbetween();
        ed.escolher_final(1, 4);
        ed.escolher_final(1, 2);
        ed.escolher_final(2, 0);
        assert_eq!(ed.inbetween_teste(), "escolher camada 1 frame 4", "mesmo frame, vazio e outra camada não servem");
        ed.escolher_final(1, 0);
        assert_eq!(ed.inbetween_teste(), "caminho 1..5 pontos 2 extra 0");
        assert_eq!(lugares(&ed), [0, 10, 20, 30, 0]);
        ed.ajustar(|a| a.extra = 3);
        assert_eq!((ed.projeto.camadas[1].duracao(), &ed.projeto.camadas[2]), (8, &antes[2]), "só esta camada cresce");
        ed.ajustar(|a| {
            adicionar_ponto(&mut a.pontos, 0, 0.5);
        });
        ed.desfazer(0.0);
        ed.desfazer(0.0);
        assert_eq!(ed.inbetween_teste(), "caminho 1..5 pontos 2 extra 0");
        // salvar no meio não grava os frames ainda não aceitos
        ed.estrutura_suja = true;
        ed.salvar();
        let (disco, _) = clipbook_arquivo::carregar_pasta(&ed.dir).unwrap();
        assert_eq!(disco.camadas, antes);
        ed.cancelar_inbetween();
        assert_eq!(ed.projeto.camadas, antes);
        assert!(!ed.historico.pode_desfazer());
        // agora de verdade
        ed.frame = 0;
        ed.tocar_inbetween();
        ed.escolher_final(1, 4);
        ed.pronto_caminho(false);
        assert_eq!((ed.inbetween_teste().as_str(), lugares(&ed)), ("nada", vec![0, 10, 20, 30, 0]));
        ed.desfazer(0.0);
        assert_eq!(ed.projeto.camadas, antes, "um desfazer só");
        let _ = std::fs::remove_dir_all(ed.dir.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn pergunta_antes_de_trocar_e_reabre_igual_do_disco() {
        let mut ed = editor("trocar", true);
        let antes = ed.projeto.camadas.clone();
        ed.tocar_inbetween();
        ed.escolher_final(1, 4);
        ed.pronto_caminho(false);
        assert!(matches!(&ed.inbetween, Inbetween::Caminho(c) if matches!(c.balao, Some(Balao::Trocar(1)))), "pergunta");
        ed.cancelar_inbetween();
        assert_eq!(ed.projeto.camadas, antes, "nada foi apagado");
        ed.tocar_inbetween();
        ed.escolher_final(1, 4);
        ed.ajustar(|a| {
            let i = adicionar_ponto(&mut a.pontos, 0, 0.4);
            a.pontos[i].p = [20.0, 30.0];
            alternar_curva(&mut a.pontos, i);
            a.velocidade = PRONTAS[3].1;
        });
        ed.pronto_caminho(true);
        let m = ed.projeto.camadas[1].movimentos.clone();
        ed.salvar();
        // fecha e abre
        let (p, avisos) = clipbook_arquivo::carregar_pasta(&ed.dir).unwrap();
        assert!(avisos.is_empty() && p.camadas == ed.projeto.camadas);
        let mut ed = Editor::new(p, ed.dir.clone());
        (ed.camada, ed.frame) = (1, 2);
        ed.tocar_inbetween();
        assert!(ed.inbetween_teste().starts_with("perguntar"));
        let pronto = ed.projeto.camadas.clone();
        ed.reabrir_caminho(m[0].id, true);
        assert_eq!(ed.inbetween_teste(), "caminho 1..5 pontos 3 extra 0");
        assert_eq!(ed.projeto.camadas, pronto, "reabre exatamente como estava");
        ed.pronto_caminho(false);
        assert!(!ed.historico.pode_desfazer(), "nada mudou");
        // caminho novo: volta a ser uma linha reta
        ed.reabrir_caminho(m[0].id, false);
        assert_eq!(lugares(&ed), [0, 10, 20, 30, 0]);
        ed.cancelar_inbetween();
        // desenhar num frame criado faz ele contar como desenho
        ed.projeto.preparar_para_desenhar(1, 2);
        ed.reabrir_caminho(m[0].id, true);
        ed.pronto_caminho(false);
        assert!(ed.caminho_aberto(), "pergunta de novo");
        let _ = std::fs::remove_dir_all(ed.dir.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn lado_a_lado_cria_e_travada_nao_comeca() {
        let mut ed = editor("lado", false);
        ed.projeto.camadas[1].celulas.drain(1..4);
        ed.tocar_inbetween();
        ed.escolher_final(1, 1);
        assert_eq!(ed.inbetween_teste(), "caminho 1..5 pontos 2 extra 3");
        ed.cancelar_inbetween();
        ed.projeto.camadas[1].travada = true;
        ed.tocar_inbetween();
        assert_eq!(ed.inbetween_teste(), "nada");
        assert!(ed.aviso_pendente.take().is_some());
    }
}
