//! Editar um symbol por dentro.
//!
//! As camadas do symbol tomam o lugar das da cena, e o editor inteiro funciona nelas. Ao sair,
//! tudo o que foi feito lá dentro vira um passo só do desfazer da cena.

use clipbook_nucleo::{Camada, Camera, Celula, Desenho, FaixaAudio, Historico, Instancia, Mudanca, Pose, Retangulo, Simbolo};
use clipbook_render::{cena_de_fundo, compor_regiao, onion_da_cena, onion_no_fundo, Cena, OpcoesOnion};
use eframe::egui::{self, vec2, FontId, Sense, Vec2};

use super::super::{Editor, Ferramenta};
use super::{Janela, Nomear};
use crate::icones::{self, Icone};
use crate::tema::*;

/// Quanto da cena aparece em volta do symbol.
const CENA_APAGADA: f32 = 0.3;

/// A cena apagada em volta do symbol aberto.
struct Fundo {
    imagem: Desenho,
    /// Onde ela fica, nos pixels de dentro.
    alvo: Retangulo,
    /// Que parte da cena ela mostra, por onde se olha, e a câmera daquela hora.
    rc: Retangulo,
    i: Instancia,
    camera: Option<Pose>,
    instante: f64,
    /// Com os frames vizinhos da cena por cima, e os ajustes do onion com que foi feita.
    com_onion: Option<(OpcoesOnion, Desenho)>,
}

/// Um symbol aberto, e como estava o que ficou do lado de fora.
pub(in super::super) struct Nivel {
    pub simbolo: u64,
    /// Criado agora pelo "Novo": se ficar vazio, sai da Biblioteca.
    novo: bool,
    camadas: Vec<Camada>,
    audios: Vec<FaixaAudio>,
    simbolos: Vec<Simbolo>,
    historico: Historico,
    frame: u32,
    /// O instante, numa camada Tweening.
    fracao: f64,
    pub camada: usize,
    escolha: Option<usize>,
    ferramenta: Ferramenta,
    vista: (f32, f32, Vec2),
    /// A câmera é da cena. Aqui dentro fica uma parada, que só deixa desenhar fora do canvas.
    camera: Option<Camera>,
    fundo: Option<Fundo>,
    /// Desenho de uma camada Tweening num ponto vazio (camada, instante): o Animar põe ali.
    para_tween: Option<(usize, f64)>,
    /// O nome foi escolhido no cartão do Animar: a camada, se ainda tem o automático, acompanha.
    batizado: bool,
}

impl Editor {
    pub(in super::super) fn dentro_de_simbolo(&self) -> bool {
        !self.simbolos.niveis.is_empty()
    }

    /// Imagem no lugar do papel: a cena, apagada (com os vizinhos dela, se o onion aparece).
    pub(in super::super) fn fundo_do_simbolo(&self, onion: bool) -> Option<(&Desenho, Retangulo)> {
        let f = self.simbolos.niveis.last()?.fundo.as_ref()?;
        let com = f.com_onion.as_ref().filter(|_| onion).map(|(_, d)| d);
        Some((com.unwrap_or(&f.imagem), f.alvo))
    }

    /// Um symbol de um frame só não tem vizinhos: o onion mostra então os frames vizinhos da cena,
    /// no lugar em que estão. Com mais frames, valem os do próprio symbol, como em qualquer camada.
    pub(in super::super) fn atualizar_onion_de_fora(&mut self) {
        let um_so = self.projeto.camadas.iter().all(|c| !c.tweening() && c.celulas.len() < 2);
        let quer = Some(self.onion).filter(|o| o.ativo && um_so);
        let Some(n) = self.simbolos.niveis.last() else { return };
        if n.fundo.as_ref().is_none_or(|f| f.com_onion.as_ref().map(|(o, _)| *o) == quer) {
            return;
        }
        let mut n = self.simbolos.niveis.pop().unwrap();
        let f = n.fundo.as_mut().unwrap();
        f.com_onion = quer.map(|o| {
            // a cena de fora volta por um instante
            std::mem::swap(&mut self.projeto.camadas, &mut n.camadas);
            std::mem::swap(&mut self.projeto.camera, &mut n.camera);
            let px = onion_da_cena(&Cena { cache: Some(&self.simbolos.cache), instante: f.instante, camera: f.camera, camada_ativa: n.camada, onion: Some(o), ..Cena::simples(&self.projeto, n.frame) }, &f.rc);
            std::mem::swap(&mut self.projeto.camadas, &mut n.camadas);
            std::mem::swap(&mut self.projeto.camera, &mut n.camera);
            let (w, h) = (f.alvo.largura(), f.alvo.altura());
            let mut fundo = f.imagem.copiar_reduzido(&Retangulo::novo(0, 0, w as i32, h as i32), 0);
            onion_no_fundo(&mut fundo, px, &f.rc, &f.i, &f.alvo);
            (o, Desenho::de_px(w, h, &fundo))
        });
        self.simbolos.niveis.push(n);
        self.recompor = true;
    }

    pub(in super::super) fn abrir_escolhido(&mut self) {
        let Some((cel, k, i)) = self.simbolo_escolhido() else { return };
        self.firmar_simbolo();
        // a cena sem a instância que vai ser editada
        let mut p = self.projeto.camadas.clone();
        // (invisível, e não fora: quem está preso nela continua no lugar)
        match &mut p[self.camada].tween {
            Some(t) => t.chaves.iter_mut().for_each(|k| k.i.opacidade = 0.0),
            None => p[self.camada].celulas[cel].simbolos[k].opacidade = 0.0,
        }
        let quadro = self.quadro_agora(&i);
        let fundo = self.cena_apagada(&i, p);
        self.entrar(i.simbolo, Some(k), quadro, Some(fundo), false);
        if self.tween_fora() {
            self.aviso_pendente = Some(t!("O que você mudar aqui muda no movimento inteiro").into());
        }
    }

    /// A camada de fora era Tweening?
    fn tween_fora(&self) -> bool {
        self.simbolos.niveis.last().is_some_and(|n| n.camadas.get(n.camada).is_some_and(|c| c.tweening()))
    }

    /// A cena (com as camadas `p` no lugar das de agora), apagada, vista de dentro de `i`.
    fn cena_apagada(&mut self, i: &Instancia, mut p: Vec<Camada>) -> Fundo {
        let instante = self.instante();
        // a camada dele pode andar menos que a cena: aí as outras ficam como sem a câmera
        let camera = (self.camera_da_cena() && self.na_cena(self.camada).is_none()).then(|| self.pose_agora());
        std::mem::swap(&mut self.projeto.camadas, &mut p);
        let (mut alvo, mut rc) = (self.projeto.canvas(), self.projeto.canvas());
        if self.projeto.camera_ligada().is_some() {
            // o symbol pode estar longe do canvas: a cena em volta dele
            alvo = alvo.folga(alvo.largura().min(alvo.altura()) as i32 / 2);
            let m = i.matriz();
            let q = [(alvo.x0, alvo.y0), (alvo.x1, alvo.y0), (alvo.x1, alvo.y1), (alvo.x0, alvo.y1)].map(|(x, y)| [0, 1].map(|k| m[k] * x as f64 + m[k + 2] * y as f64 + m[k + 4]));
            let lado = |k: usize, f: fn(f64, f64) -> f64| q.iter().map(|v| v[k]).reduce(f).unwrap() as i32;
            rc = Retangulo::novo(lado(0, f64::min) - 1, lado(1, f64::min) - 1, lado(0, f64::max) + 2, lado(1, f64::max) + 2).cortar(&self.projeto.area());
            if rc.pixels() > 16_000_000 {
                let (x, y) = (i.p[0] as i32, i.p[1] as i32);
                rc = rc.cortar(&Retangulo::novo(x - 2000, y - 2000, x + 2000, y + 2000));
            }
        }
        let cena = compor_regiao(&Cena { cache: Some(&self.simbolos.cache), imagem_de_fundo: self.fundo_do_simbolo(false), instante, camera, ..Cena::simples(&self.projeto, self.frame) }, &rc);
        std::mem::swap(&mut self.projeto.camadas, &mut p);
        let fundo = cena_de_fundo(&self.projeto, cena, &rc, i, &alvo, CENA_APAGADA);
        Fundo { imagem: Desenho::de_px(alvo.largura(), alvo.altura(), &fundo), alvo, rc, i: i.clone(), camera, instante, com_onion: None }
    }

    /// Camada Tweening num ponto vazio (relatório 4.1): um symbol novo, com o nome da camada,
    /// aberto para desenhar no lugar, com a cena apagada em volta. O Animar põe ele ali.
    pub(in super::super) fn desenhar_no_tween(&mut self) {
        let (c, f) = (self.camada, self.instante());
        self.confirmar_selecao();
        self.soltar_simbolo();
        let nome = self.projeto.nome_livre_de(&self.projeto.camadas[c].nome);
        let antes = self.projeto.simbolos.clone();
        // dentro e fora são o mesmo lugar: o symbol nasce onde foi desenhado
        let fundo = self.cena_apagada(&Instancia::nova(0, [0.0, 0.0]), self.projeto.camadas.clone());
        let camadas = self.projeto.camada_de_um_frame(Celula::vazia(1));
        let id = self.projeto.adicionar_simbolo(&nome, camadas);
        let ferramenta = self.ferramenta;
        self.entrar(id, None, 0, Some(fundo), true);
        let n = self.simbolos.niveis.last_mut().unwrap();
        (n.simbolos, n.para_tween) = (antes, Some((c, f)));
        self.ferramenta = if matches!(ferramenta, Ferramenta::Pincel | Ferramenta::Borracha | Ferramenta::Balde) { ferramenta } else { Ferramenta::Pincel };
        self.aviso_pendente = Some(t!("Desenhe e toque em Animar").into());
    }

    /// Desenhando para uma camada Tweening (o OK vira Animar)?
    pub(in super::super) fn desenhando_para_tween(&self) -> bool {
        self.simbolos.niveis.last().is_some_and(|n| n.para_tween.is_some())
    }

    /// Terminar o que se faz dentro do symbol (OK, Animar, Voltar). Um desenho para uma camada
    /// Tweening ganha um nome antes de ir para ela. `true` se estava dentro de um symbol.
    pub(in super::super) fn terminar_simbolo(&mut self) -> bool {
        if self.desenhando_para_tween() {
            self.confirmar_selecao();
            if !self.projeto.desenhos_vazios(&self.projeto.camadas) {
                self.pedir_nome_do_animado();
                return true;
            }
        }
        self.sair_do_simbolo()
    }

    /// O cartão do nome, já com a sugestão escrita. O desenho inteiro é este symbol: aqui dentro
    /// nunca nasce outro do mesmo desenho.
    pub(in super::super) fn pedir_nome_do_animado(&mut self) {
        self.aviso_pendente = Some(String::new()); // "Desenhe e toque em Animar" cobriria o nome
        self.simbolos.janela = Some(Janela::Nome(Nomear::Animado, self.nome_do_aberto(), true));
    }

    pub(super) fn nome_do_aberto(&self) -> String {
        self.simbolos.niveis.last().and_then(|n| self.projeto.simbolo(n.simbolo)).map(|s| s.nome.clone()).unwrap_or_default()
    }

    /// Animar, com o nome escolhido (`None` = fica a sugestão).
    pub(in super::super) fn animar_com_nome(&mut self, nome: Option<&str>) {
        self.simbolos.janela = None;
        self.teclado.fechar();
        if let (Some(nome), Some(n)) = (nome, self.simbolos.niveis.last_mut().filter(|n| n.para_tween.is_some())) {
            if let Some(s) = self.projeto.simbolos.iter_mut().find(|s| s.id == n.simbolo && s.nome != nome) {
                s.nome = nome.to_owned();
                n.batizado = true;
            }
        }
        self.sair_do_simbolo();
    }

    /// "Usar symbol" no lugar do desenho: sai sem nada e abre a Biblioteca para pôr um ali.
    pub(in super::super) fn usar_symbol_no_tween(&mut self) {
        let Some((c, f)) = self.simbolos.niveis.last().and_then(|n| n.para_tween) else { return };
        self.sair_do_simbolo();
        self.aviso_pendente = None;
        self.tw.encher = Some((c, f));
        self.abrir_para_tweening();
    }

    /// Symbol da Biblioteca, sem uma instância no frame: abre sobre o papel.
    pub(in super::super) fn abrir_da_biblioteca(&mut self, id: u64) {
        self.entrar(id, None, 0, None, false);
    }

    /// Symbol vazio, já aberto para desenhar.
    pub(in super::super) fn novo_simbolo(&mut self) {
        self.confirmar_selecao();
        self.soltar_simbolo();
        let nome = self.projeto.nome_livre("Symbol");
        let antes = self.projeto.simbolos.clone();
        let camadas = self.projeto.camada_de_um_frame(Celula::vazia(1));
        let id = self.projeto.adicionar_simbolo(&nome, camadas);
        self.entrar(id, None, 0, None, true);
        // o desfazer da cena volta para antes do symbol existir
        self.simbolos.niveis.last_mut().unwrap().simbolos = antes;
        self.ferramenta = Ferramenta::Pincel;
        self.aviso_pendente = Some(t!("Desenhe o symbol e toque em OK").into());
    }

    fn entrar(&mut self, id: u64, escolha: Option<usize>, quadro: u32, fundo: Option<Fundo>, novo: bool) {
        self.cancelar_inbetween();
        self.confirmar_selecao();
        self.soltar_simbolo();
        let Some(camadas) = self.projeto.simbolo(id).map(|s| s.camadas.clone()) else { return };
        let parada = self.projeto.camera_ligada().map(|_| Camera::nova(self.projeto.largura, self.projeto.altura));
        let fracao = if self.tween_escolhida() { self.fracao } else { 0.0 };
        self.cam.fechar();
        self.tw.fechar();
        let nivel = Nivel {
            camera: std::mem::replace(&mut self.projeto.camera, parada),
            simbolo: id,
            novo,
            camadas: std::mem::replace(&mut self.projeto.camadas, camadas),
            audios: std::mem::take(&mut self.projeto.audios),
            simbolos: self.projeto.simbolos.clone(),
            historico: std::mem::replace(&mut self.historico, Historico::de_dentro()),
            frame: self.frame,
            fracao,
            camada: self.camada,
            escolha,
            ferramenta: self.ferramenta,
            vista: (self.zoom, self.rotacao, self.deslocamento),
            fundo,
            para_tween: None,
            batizado: false,
        };
        self.simbolos.niveis.push(nivel);
        // um symbol pode ter camadas Tweening; começa numa normal, se houver
        let n = self.projeto.camadas.len();
        self.camada = (0..n).rev().find(|&c| !self.projeto.camadas[c].tweening()).unwrap_or(n - 1);
        self.trocar_de_mundo(quadro);
        self.ajustar_a_tela();
    }

    /// As camadas agora são outras: nada do que estava aberto vale.
    fn trocar_de_mundo(&mut self, frame: u32) {
        (self.tocando, self.painel_audio, self.painel_camadas, self.painel_aberto) = (false, false, false, false);
        (self.simbolos.gaveta, self.simbolos.janela, self.camada_config) = (false, None, None);
        self.simbolos.cartao = None;
        (self.arrasto, self.arrasto_laco, self.audio_sel) = (None, None, usize::MAX);
        self.linhas.sair_de_selecionar();
        self.linhas.estrutura_mudou();
        self.textura = None;
        self.ir_para(frame);
    }

    /// Volta um nível. `true` se estava dentro de um symbol.
    pub(in super::super) fn sair_do_simbolo(&mut self) -> bool {
        if !self.dentro_de_simbolo() {
            return false;
        }
        self.cancelar_inbetween();
        self.confirmar_selecao();
        self.soltar_simbolo();
        let n = self.simbolos.niveis.pop().unwrap();
        let camadas = std::mem::replace(&mut self.projeto.camadas, n.camadas);
        let vazio = n.novo && self.projeto.desenhos_vazios(&camadas);
        let mudancas = std::mem::replace(&mut self.historico, n.historico).resumir(&self.projeto);
        self.projeto.audios = n.audios;
        self.projeto.camera = n.camera;
        if vazio {
            self.projeto.simbolos.retain(|s| s.id != n.simbolo);
        } else if let Some(s) = self.projeto.simbolos.iter_mut().find(|s| s.id == n.simbolo) {
            s.camadas = camadas;
        }
        let nome = self.projeto.simbolo(n.simbolo).map(|s| s.nome.clone());
        self.historico.abrir_grupo();
        mudancas.into_iter().for_each(|m| self.historico.registrar(m));
        if self.projeto.simbolos != n.simbolos {
            self.historico.registrar(Mudanca::Simbolos { antes: n.simbolos, depois: self.projeto.simbolos.clone() });
        }
        // Animar: o desenho entra no keyframe da camada Tweening, no mesmo passo do desfazer
        let animar = n.para_tween.filter(|_| !vazio);
        if let Some((c, f)) = animar {
            let batismo = nome.clone().filter(|_| n.batizado);
            self.historico.estrutura(&mut self.projeto, |p| {
                p.encher_chave(c, f, n.simbolo);
                let automatico = p.camadas[c].nome.strip_prefix("Tweening ").is_some_and(|k| k.parse::<u32>().is_ok());
                if let Some(nome) = batismo.filter(|_| automatico) {
                    p.camadas[c].nome = nome;
                }
            });
        }
        self.historico.fechar_grupo();
        self.simbolos.limpar();
        self.camada = n.camada.min(self.projeto.camadas.len() - 1);
        self.trocar_de_mundo(n.frame);
        self.mudou_estrutura(self.agora);
        (self.zoom, self.rotacao, self.deslocamento) = n.vista;
        self.rotacao_livre = self.rotacao;
        self.ferramenta = n.ferramenta;
        self.fracao = n.fracao;
        if let Some(k) = n.escolha.filter(|_| !self.projeto.camadas[self.camada].tweening()) {
            self.escolher_simbolo(k);
        }
        if n.para_tween.is_some() {
            self.aviso_pendente = Some(match animar {
                Some(_) => {
                    self.usou_simbolo(n.simbolo);
                    t!("Pronto! Ande na timeline e arraste o desenho").into()
                }
                None => t!("Nada desenhado: a camada continua vazia").into(),
            });
        } else if n.novo {
            self.aviso_pendente = Some(match nome {
                Some(nome) => {
                    self.usou_simbolo(n.simbolo);
                    tf!("{nome} está na Biblioteca", nome = nome)
                }
                None => t!("O symbol estava vazio, então não foi criado.").into(),
            });
        }
        true
    }

    /// Roda `f` com o projeto inteiro montado, como se nenhum symbol estivesse aberto.
    pub(in super::super) fn com_tudo_montado<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        if !self.dentro_de_simbolo() {
            return f(self);
        }
        let dentro = (self.projeto.camadas.clone(), self.projeto.audios.clone(), self.projeto.simbolos.clone(), self.projeto.camera.clone());
        let mut camadas = dentro.0.clone();
        for n in self.simbolos.niveis.iter().rev() {
            if let Some(s) = self.projeto.simbolos.iter_mut().find(|s| s.id == n.simbolo) {
                s.camadas = camadas;
            }
            camadas = n.camadas.clone();
        }
        self.projeto.camadas = camadas;
        self.projeto.audios = self.simbolos.niveis[0].audios.clone();
        self.projeto.camera = self.simbolos.niveis[0].camera.clone();
        let r = f(self);
        (self.projeto.camadas, self.projeto.audios, self.projeto.simbolos, self.projeto.camera) = dentro;
        r
    }

    /// "Cena › Robô" no alto do canvas. Tocar volta um nível.
    pub(in super::super) fn onde_estou(&mut self, ctx: &egui::Context) {
        let nome = |id: u64| self.projeto.simbolo(id).map(|s| s.nome.clone()).unwrap_or_default();
        let nomes: Vec<String> = self.simbolos.niveis.iter().map(|n| nome(n.simbolo)).collect();
        let Some(atual) = nomes.last().cloned() else { return };
        let antes = if nomes.len() > 1 { t!("Cena › … ›") } else { t!("Cena ›") };
        let area = self.area_canvas;
        let resp = egui::Area::new(egui::Id::unique("onde_estou"))
            .fixed_pos(egui::pos2(area.min.x + 8.0, area.min.y + 8.0))
            .order(egui::Order::Middle)
            .fade_in(false)
            .show(ctx, |ui| {
                let g = ui.painter().layout_no_wrap(antes.into(), FontId::proportional(14.0), TEXTO_FRACO);
                let mut job = egui::text::LayoutJob::simple_singleline(atual, FontId::proportional(15.0), TEXTO);
                job.wrap = egui::text::TextWrapping::truncate_at_width(area.width() * 0.5);
                let n = ui.painter().layout_job(job);
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + n.size().x + 46.0, 34.0), Sense::click());
                let p = ui.painter();
                p.rect_filled(r, 12, PAINEL.gamma_multiply(0.92));
                let (x, y, l) = (r.min.x + 10.0, r.center().y, g.size().x);
                p.galley(egui::pos2(x, y - g.size().y / 2.0), g, TEXTO_FRACO);
                icones::desenhar(p, icones::area(egui::pos2(x + l + 13.0, y), 15.0), Icone::Symbols, super::super::inbetween::AZUL_CLARO);
                p.galley(egui::pos2(x + l + 25.0, y - n.size().y / 2.0), n, TEXTO);
                resp
            })
            .inner;
        self.linhas.lugares.botoes.insert("onde estou", resp.rect.center());
        if resp.clicked() {
            self.terminar_simbolo();
        }
    }
}
