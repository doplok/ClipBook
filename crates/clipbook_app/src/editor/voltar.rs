//! O botão (ou gesto) voltar do celular: desfaz uma coisa aberta por toque, da mais de cima para a
//! mais de baixo.

use eframe::egui;

use super::inbetween::Inbetween;
use super::{menu, Editor};

impl Editor {
    /// `false` = não havia mais nada aberto no editor.
    pub fn voltar_um_passo(&mut self, ctx: &egui::Context) -> bool {
        if ctx.input(|i| i.pointer.any_down()) || self.movendo_agora() {
            return true; // no meio de um gesto, ou refazendo os desenhos
        }
        if self.gravador.aberto() {
            self.gravador_voltar();
            return true;
        }
        if egui::Popup::is_any_open(ctx) {
            egui::Popup::close_all(ctx);
            return true;
        }
        // no nome do Animar, voltar é Pular
        if matches!(self.simbolos.janela, Some(super::simbolos::Janela::Nome(super::simbolos::Nomear::Animado, ..))) {
            self.animar_com_nome(None);
            return true;
        }
        // balões e menus pequenos, depois folhas e cartões
        let fechou = self.linhas.largar_menu() || self.cam.fechar_balao() || self.tw.fechar_balao() || self.simbolos.janela.take().is_some() || self.seletor_cor.take().is_some() || std::mem::take(&mut self.conta_gotas_ativo);
        if fechou || self.voltar_trazer() {
            return true;
        }
        if self.menu_aberto {
            if self.menu_pagina == menu::Pagina::Spritesheet {
                self.menu_pagina = menu::Pagina::Biblioteca; // com os marcados
            } else if self.menu_pagina != menu::Pagina::Biblioteca || !self.simbolos.biblioteca.voltar() {
                let primeira = self.menu_pagina == menu::Pagina::Lista || (self.menu_pagina == menu::Pagina::Biblioteca && self.simbolos.biblioteca.direto);
                self.menu_aberto = !primeira;
                self.menu_pagina = menu::Pagina::Lista;
            }
            return true;
        }
        if self.camada_config.take().is_some() {
            return true;
        }
        for aberto in [&mut self.painel_camadas, &mut self.ficha, &mut self.painel_onion, &mut self.tipos_abertos, &mut self.painel_aberto, &mut self.simbolos.gaveta, &mut self.tw.grafico, &mut self.tw.prendendo] {
            if std::mem::take(aberto) {
                return true;
            }
        }
        if self.simbolos.cartao.take().is_some() || self.cam.fechar_cartao() {
            return true;
        }
        if self.tela_cheia {
            self.tela_cheia = false;
            self.parar_play();
            return true;
        }
        if self.tocando {
            self.parar_play();
            return true;
        }
        if self.mover.is_some() {
            self.cancelar_mover();
            return true;
        }
        if !matches!(self.inbetween, Inbetween::Nada) {
            if !self.fechar_do_caminho() {
                self.cancelar_inbetween();
            }
            return true;
        }
        if self.linhas.marcando_frames() {
            self.linhas.sair_de_selecionar();
            return true;
        }
        if self.painel_audio {
            self.painel_audio = false;
            return true;
        }
        // o mesmo que o OK
        if self.selecao.is_some() {
            self.confirmar_selecao();
            return true;
        }
        if self.cam.escolhida {
            self.firmar_camera();
            self.cam.fechar();
            return true;
        }
        if self.tween_escolhida() {
            self.sair_do_tween();
            return true;
        }
        if self.simbolo_escolhido().is_some() {
            self.soltar_simbolo();
            return true;
        }
        if self.linhas.esta_aberta() {
            self.abrir_linhas(false);
            return true;
        }
        self.terminar_simbolo()
    }
}
