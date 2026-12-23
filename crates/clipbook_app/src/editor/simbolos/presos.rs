//! Prender um symbol em outro: escolher quem leva, soltar e mostrar quem está preso em quem.

use clipbook_nucleo::{depende, Instancia};
use clipbook_render::quadro;
use eframe::egui::{self, Color32, Pos2, Stroke};

use super::super::tweening::contorno;
use super::super::Editor;

/// Linha que liga um symbol a quem o leva, e o contorno de quem pode levar.
const PRESO: Color32 = Color32::from_rgb(0xA9, 0x6B, 0xFF);

impl Editor {
    /// O instante dos keyframes, ou o frame numa camada normal.
    fn hora(&self) -> f64 {
        if self.tween_escolhida() { self.instante() } else { self.frame as f64 }
    }

    pub(in super::super) fn comecar_a_prender(&mut self) {
        let c = self.camada;
        if self.simbolo_escolhido().is_none() || self.camada_bloqueada(c) {
            return;
        }
        if self.quem_esta_aqui().is_empty() {
            self.aviso_pendente = Some(t!("Não há outro symbol neste instante para levar este.").into());
            return;
        }
        self.tw.prendendo = true;
    }

    /// Os outros symbols que aparecem agora, de baixo para cima: camada, posição e como estão.
    fn quem_esta_aqui(&self) -> Vec<(usize, usize, Instancia, u32)> {
        let Some((_, eu, _)) = self.simbolo_escolhido() else { return Vec::new() };
        let mut v = Vec::new();
        for (c, cam) in self.projeto.camadas.iter().enumerate().filter(|(_, c)| c.visivel) {
            let Some((cel, t)) = self.projeto.celula_viva_em(c, self.instante()) else { continue };
            let _ = cam;
            v.extend(cel.simbolos.iter().enumerate().filter(|(k, _)| (c, *k) != (self.camada, eu)).map(|(k, i)| (c, k, i.clone(), t)));
        }
        v
    }

    /// Prender nele fecharia uma roda?
    fn fecha_roda(&self, c: usize, k: usize) -> bool {
        let Some((_, eu, _)) = self.simbolo_escolhido() else { return true };
        let quem = |c, k| self.projeto.quem_e(c, k, self.instante()).filter(|q| *q != 0);
        quem(c, k).zip(quem(self.camada, eu)).is_some_and(|(p, eu)| depende(&self.projeto.camadas, p, eu))
    }

    fn nome_da_copia(&self, c: usize, i: &Instancia) -> String {
        let cam = &self.projeto.camadas[c];
        if cam.tweening() { cam.nome.clone() } else { self.projeto.simbolo(i.simbolo).map(|s| s.nome.clone()).unwrap_or_default() }
    }

    /// O toque em quem vai levar o escolhido.
    pub(super) fn prender_no_ponto(&mut self, q: [f64; 2], raio: f64) {
        let Some((_, eu, i)) = self.simbolo_escolhido() else { return };
        let toca = |(c, _, i, t): &&(usize, usize, Instancia, u32)| self.simbolos.cache.toca(&self.projeto, i, quadro(&self.projeto, i, *t), self.noutra_camada(self.camada, *c, q), raio);
        let Some((c, k, dele, _)) = self.quem_esta_aqui().iter().rev().find(toca).cloned() else {
            self.aviso_pendente = Some(t!("Toque num symbol com contorno roxo").into());
            return;
        };
        let (meu, outro) = (self.nome_da_copia(self.camada, &i), self.nome_da_copia(c, &dele));
        if self.fecha_roda(c, k) {
            self.aviso_pendente = Some(tf!("{outro} já está preso em {meu}: não dá para fechar a roda", outro = outro, meu = meu));
            return;
        }
        let (camada, f, agora, frame) = (self.camada, self.hora(), self.instante(), self.frame);
        let escolha = self.simbolos.escolha;
        let mut feito = false;
        self.estrutura(self.agora, |p| {
            let pai = if p.camadas[c].tweening() {
                p.quem_e(c, k, agora)
            } else {
                p.camadas[c].celula_no_frame(frame).map(|cel| p.identificar(c, cel, k))
            };
            feito = pai.is_some() && p.prender(camada, eu, pai, f);
        });
        self.simbolos.escolha = escolha;
        self.tw.prendendo = false;
        self.aviso_pendente = Some(if feito { tf!("{meu} preso em {outro}, daqui até você soltar", meu = meu, outro = outro) } else { t!("Não deu para prender aqui").into() });
    }

    /// Quem leva o escolhido agora.
    pub(in super::super) fn quem_leva_o_escolhido(&self) -> Option<String> {
        if self.tween_escolhida() {
            return self.projeto.quem_leva(self.camada, 0, self.hora()).map(|id| self.projeto.nome_do_sujeito(id).unwrap_or("outro").to_owned());
        }
        let (_, k, _) = self.simbolo_escolhido()?;
        let id = self.projeto.quem_leva(self.camada, k, self.hora())?;
        Some(self.projeto.nome_do_sujeito(id).unwrap_or("outro").to_owned())
    }

    pub(in super::super) fn soltar_de_quem_leva(&mut self) {
        let (c, f) = (self.camada, self.hora());
        let k = if self.tween_escolhida() { 0 } else { self.simbolo_escolhido().map_or(0, |e| e.1) };
        if self.camada_bloqueada(c) {
            return;
        }
        let escolha = self.simbolos.escolha;
        self.estrutura(self.agora, |p| {
            p.prender(c, k, None, f);
        });
        self.simbolos.escolha = escolha;
        self.aviso_pendente = Some(t!("Solto: daqui em diante fica onde está").into());
    }

    /// Onde está quem tem esta identidade, agora: a camada, a posição e o pivô.
    fn lugar_de(&self, id: u64) -> Option<(usize, usize, [f64; 2])> {
        let f = self.instante();
        for (c, cam) in self.projeto.camadas.iter().enumerate() {
            if cam.tweening() {
                if cam.id == id {
                    return Some((c, 0, self.projeto.tween_sempre(c, f)?.p));
                }
                continue;
            }
            if let Some((cel, _)) = self.projeto.celula_viva_em(c, f) {
                if let Some(k) = cel.simbolos.iter().position(|s| s.quem == id) {
                    return Some((c, k, cel.simbolos[k].p));
                }
            }
        }
        None
    }

    /// Linhas roxas entre o symbol escolhido, quem o leva e quem ele leva.
    pub(super) fn desenhar_presos(&self, p: &egui::Painter, k: usize, i: &Instancia, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        let tela = |c: usize, q: [f64; 2]| para_tela(self.noutra_camada(c, self.camada, q).map(|v| v as f32));
        let liga = |a: Pos2, b: Pos2| {
            p.line_segment([a, b], Stroke::new(5.0, Color32::from_white_alpha(130)));
            p.line_segment([a, b], Stroke::new(2.5, PRESO));
            p.circle(b, 5.0, PRESO, Stroke::new(1.5, Color32::WHITE));
        };
        let f = self.instante();
        let (mut c, mut k2, mut de) = (self.camada, k, i.p);
        for _ in 0..32 {
            let Some((c3, k3, q)) = self.projeto.quem_leva(c, k2, f).and_then(|id| self.lugar_de(id)) else { break };
            liga(tela(c, de), tela(c3, q));
            (c, k2, de) = (c3, k3, q);
        }
        let Some(eu) = self.projeto.quem_e(self.camada, k, f).filter(|q| *q != 0) else { return };
        for c in 0..self.projeto.camadas.len() {
            let Some((cel, _)) = self.projeto.celula_viva_em(c, f) else { continue };
            for (j, s) in cel.simbolos.iter().enumerate() {
                if self.projeto.quem_leva(c, j, f) == Some(eu) {
                    liga(tela(c, s.p), tela(self.camada, i.p));
                }
            }
        }
    }

    /// Contorno roxo em quem pode levar o escolhido.
    pub(super) fn desenhar_quem_pode_levar(&mut self, p: &egui::Painter, para_tela: &impl Fn([f32; 2]) -> Pos2) {
        let quem = self.quem_esta_aqui();
        for (c, k, i, _) in quem {
            if self.fecha_roda(c, k) {
                continue;
            }
            let pts: Vec<Pos2> = i.contorno(&self.caixa_da_instancia(&i), 10).into_iter().map(|q| para_tela(self.noutra_camada(c, self.camada, q).map(|v| v as f32))).collect();
            contorno(p, pts, PRESO);
        }
    }
}
