//! Camada Background no editor: cortar na agulha, as opções de cada pedaço (Visível, Cor,
//! Desenhar, Limpar desenho) e puxar a divisa entre dois pedaços.

use clipbook_nucleo::{Mudanca, PedacoFundo};
use eframe::egui::{self, vec2, Color32, RichText, Ui};


use super::cor::AlvoCor;
use super::Editor;
use crate::tema::*;

/// Cores prontas do fundo: papel, branco, cinzas e tons claros que não cansam a vista.
pub const CORES_DO_FUNDO: [[u8; 4]; 10] = [
    [250, 249, 246, 255],
    [255, 255, 255, 255],
    [236, 236, 236, 255],
    [40, 40, 44, 255],
    [255, 236, 214, 255],
    [255, 244, 196, 255],
    [214, 236, 216, 255],
    [212, 232, 247, 255],
    [232, 220, 247, 255],
    [247, 214, 222, 255],
];

impl Editor {
    /// O pedaço do Background no frame da agulha.
    pub(super) fn pedaco_do_fundo(&self) -> Option<usize> {
        let b = self.projeto.background()?;
        self.projeto.camadas[b].celula_no_frame(self.frame)
    }

    pub(super) fn pedaco(&self, i: usize) -> PedacoFundo {
        self.projeto.background().and_then(|b| self.projeto.camadas[b].celulas.get(i)).and_then(|c| c.fundo).unwrap_or_default()
    }

    /// Tesoura na agulha, com o Background escolhido. Os dois pedaços começam iguais.
    pub(super) fn cortar_fundo_na_agulha(&mut self) -> bool {
        let f = self.frame;
        let mut cortou = None;
        self.estrutura(self.agora, |p| cortou = p.cortar_fundo(f));
        match cortou {
            Some(_) => {
                self.aviso_fundo_cortado = true;
                true
            }
            None => {
                self.aviso_pendente = Some(t!("O fundo já troca neste frame. Mova a agulha para cortar em outro lugar.").into());
                false
            }
        }
    }

    /// Muda um pedaço do fundo como um passo do desfazer (ou junto com a edição aberta).
    pub(super) fn mudar_pedaco(&mut self, i: usize, f: impl FnOnce(&mut PedacoFundo)) {
        let Some(b) = self.projeto.background() else { return };
        if self.camadas_antes.is_none() {
            self.camadas_antes = Some(self.projeto.camadas.clone());
        }
        if let Some(c) = self.projeto.camadas[b].celulas.get_mut(i) {
            let mut p = c.fundo.unwrap_or_default();
            f(&mut p);
            c.fundo = Some(p);
        }
        self.mudou_estrutura(self.agora);
    }

    /// Fecha o passo aberto por [`Self::mudar_pedaco`] (soltar a cor, fechar o cartão).
    pub(super) fn fechar_passo_das_camadas(&mut self) {
        if let Some(antes) = self.camadas_antes.take() {
            if antes != self.projeto.camadas {
                self.historico.registrar(Mudanca::Estrutura { antes, depois: self.projeto.camadas.clone() });
            }
        }
    }

    pub(super) fn limpar_desenho_do_fundo(&mut self, i: usize) {
        let Some(b) = self.projeto.background() else { return };
        self.estrutura(self.agora, |p| {
            if let Some(c) = p.camadas[b].celulas.get_mut(i) {
                c.desenho = None;
                c.copia = false;
            }
        });
    }

    /// Escolhe o Background para desenhar nele (pincel, balde, laço… valem para o pedaço).
    pub(super) fn desenhar_no_fundo(&mut self) {
        if let Some(b) = self.projeto.background() {
            self.escolher_camada(b);
            self.recompor = true;
        }
    }

    pub(super) fn apagar_pedaco_do_fundo(&mut self, i: usize) {
        let mut ok = false;
        self.estrutura(self.agora, |p| ok = p.apagar_pedaco_do_fundo(i));
        if !ok {
            self.aviso_pendente = Some(t!("O último pedaço do fundo não pode ser apagado.").into());
        }
    }

    /// Cartão Background: sobe de baixo, com as opções do pedaço na agulha.
    pub(super) fn janela_do_fundo(&mut self, ctx: &egui::Context) {
        let aberto = self.cartao_fundo && self.projeto.background().is_some();
        let mut ed = std::mem::take(&mut self.cartao_fundo);
        let folha = crate::movimento::folha(ctx, "background", aberto, t!("Background"), |ui, largura| {
            self.conteudo_do_background(ui, largura);
        });
        if folha.fechar || self.painel_camadas {
            ed = false;
            if folha.fechar {
                self.fechar_passo_das_camadas();
            }
        }
        // "Desenhar no fundo" fecha o cartão
        self.cartao_fundo = ed && !self.fechar_cartao_fundo;
        self.fechar_cartao_fundo = false;
    }

    /// Opções do pedaço do fundo na agulha (no painel de camadas e no cartão Background).
    pub(super) fn opcoes_do_background(&mut self, ui: &mut Ui, largura: f32) {
        egui::Frame::NONE.fill(FUNDO).corner_radius(12).inner_margin(10).show(ui, |ui| {
            self.conteudo_do_background(ui, largura - 20.0);
        });
    }

    fn conteudo_do_background(&mut self, ui: &mut Ui, largura: f32) {
        let Some(b) = self.projeto.background() else { return };
        let i = self.pedaco_do_fundo().unwrap_or(0);
        let n = self.projeto.camadas[b].celulas.len();
        let pedaco = self.pedaco(i);
        let tem_desenho = self.projeto.camadas[b].celulas.get(i).is_some_and(|c| c.desenho.is_some());
        ui.set_width(largura);
        ui.spacing_mut().item_spacing.y = 8.0;
        if n > 1 {
            let ini = self.projeto.camadas[b].inicio_da_celula(i) + 1;
            let fim = if i + 1 == n { t!("até o fim").to_string() } else { tf!("até o frame {}", ini + self.projeto.camadas[b].celulas[i].exposicao as u32 - 1) };
            crate::pecas::frase(ui, &tf!("Pedaço {} de {n} · do frame {ini} {fim}", i + 1, n = n, ini = ini, fim = fim));
        }
        let mut visivel = pedaco.visivel;
        if crate::pecas::linha_chave(ui, largura, t!("Visível"), t!("desligado, o fundo fica transparente"), &mut visivel) {
            self.mudar_pedaco(i, |p| p.visivel = visivel);
            self.fechar_passo_das_camadas();
        }
        ui.label(RichText::new(t!("Cor")).size(15.0).color(TEXTO));
        let cores: Vec<[u8; 4]> = CORES_DO_FUNDO[..7].to_vec();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if let Some(c) = crate::pecas::bolinhas_de_cor(ui, largura - 56.0, &cores, pedaco.cor) {
                self.mudar_pedaco(i, |p| (p.cor, p.visivel) = (c, true));
                self.fechar_passo_das_camadas();
            }
            // a roda de cores
            let (r, resp) = ui.allocate_exact_size(vec2(48.0, 44.0), egui::Sense::click());
            let c = r.center();
            for k in 0..12 {
                let a0 = k as f32 / 12.0 * std::f32::consts::TAU;
                let cor = egui::ecolor::Hsva::new(k as f32 / 12.0, 0.75, 0.95, 1.0);
                let pts = vec![c, c + vec2(a0.cos(), a0.sin()) * 17.0, c + vec2((a0 + 0.55).cos(), (a0 + 0.55).sin()) * 17.0];
                ui.painter().add(egui::Shape::convex_polygon(pts, Color32::from(cor), egui::Stroke::NONE));
            }
            ui.painter().circle_filled(c, 7.0, rgba_para_cor(pedaco.cor));
            if resp.clicked() {
                self.abrir_seletor_cor(AlvoCor::Fundo(i));
            }
        });
        let meio = (largura - 8.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if crate::pecas::botao_largo(ui, meio, t!("Desenhar no fundo"), true, false, true).clicked() {
                self.desenhar_no_fundo();
                self.painel_camadas = false;
                self.fechar_cartao_fundo = true;
            }
            if crate::pecas::botao_largo(ui, meio, t!("Limpar desenho"), false, false, tem_desenho).clicked() {
                self.limpar_desenho_do_fundo(i);
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if crate::pecas::botao_largo(ui, meio, t!("✂ Cortar aqui"), false, false, true).clicked() {
                self.cortar_fundo_na_agulha();
            }
            if crate::pecas::botao_largo(ui, meio, t!("Apagar pedaço"), false, true, n > 1).clicked() {
                self.apagar_pedaco_do_fundo(i);
            }
        });
        crate::pecas::frase(ui, t!("O fundo fica sempre embaixo de todas as camadas e não entra nos symbols."));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use clipbook_nucleo::Projeto;

    fn editor(nome: &str) -> Editor {
        let dir = std::env::temp_dir().join(format!("clipbook_fundo_{nome}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let pasta = dir.join("projetos").join("t");
        std::fs::create_dir_all(&pasta).unwrap();
        Editor::new(Projeto::novo("t", 64, 48, 12), pasta)
    }

    #[test]
    fn cortar_mudar_e_desfazer_o_fundo() {
        let mut ed = editor("fundo");
        ed.estrutura(0.0, |p| p.camadas[1].celulas[0].exposicao = 8);
        ed.frame = 3;
        assert!(ed.cortar_fundo_na_agulha() && ed.aviso_fundo_cortado);
        assert!(!ed.cortar_fundo_na_agulha(), "já tem corte ali");
        assert_eq!(ed.pedaco_do_fundo(), Some(1));
        ed.mudar_pedaco(1, |p| p.visivel = false);
        ed.fechar_passo_das_camadas();
        assert!(!ed.pedaco(1).visivel && ed.pedaco(0).visivel);
        assert_eq!(ed.projeto.fundo_em(5), (None, None));
        ed.desfazer(0.0);
        assert!(ed.pedaco(1).visivel);
        ed.desfazer(0.0);
        assert_eq!(ed.projeto.camadas[0].celulas.len(), 1, "o corte desfeito");
        // desenhar no fundo vale para o pedaço inteiro, sem criar frames
        ed.desenhar_no_fundo();
        assert_eq!(ed.camada, 0);
        let (c, _) = ed.projeto.preparar_para_desenhar(0, 6);
        assert_eq!((c, ed.projeto.camadas[0].celulas.len(), ed.projeto.duracao()), (0, 1, 8));
    }
}
