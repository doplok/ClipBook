//! O cartão da camada: como ela acompanha a câmera, e a máscara.

use clipbook_nucleo::{mascara_de, Distancia};
use eframe::egui::{self, vec2, Color32, Ui};

use super::menu::cabecalho;
use super::simbolos::cartoes::barra;
use super::simbolos::{folha, segmento};
use super::Editor;
use crate::tema::*;

fn frase(ui: &mut Ui, texto: &str) {
    ui.add(egui::Label::new(egui::RichText::new(crate::idioma::tr(&texto)).size(13.5).color(TEXTO_FRACO)).wrap().selectable(false));
}

impl Editor {
    /// O que escrever embaixo do nome da camada, na timeline.
    pub(super) fn aviso_da_camada(&self, c: usize) -> Option<String> {
        let cam = &self.projeto.camadas[c];
        if let Some(vai) = self.vai_junto(c) {
            return Some(if vai { t!("vai junto") } else { t!("fica") }.into());
        }
        if cam.mascara.is_some() {
            return Some(t!("máscara").into());
        }
        match cam.distancia {
            Distancia::Longe(q) if self.camera_da_cena() => return Some(tf!("profundidade {:.0}%", q * 100.0)),
            Distancia::Tela if self.camera_da_cena() => return Some(t!("fixa na tela").into()),
            _ => {}
        }
        let t = cam.tween.as_ref()?;
        let (video, cada) = clipbook_nucleo::ritmo(self.projeto.fps, t.suavidade);
        Some(tf!("{} fps", video / cada))
    }

    pub(super) fn janela_da_camada(&mut self, ctx: &egui::Context) {
        if !self.ficha {
            return;
        }
        let c = self.camada;
        let cam = &self.projeto.camadas[c];
        let (nome, distancia, mascara) = (cam.nome.clone(), cam.distancia, cam.mascara.clone());
        let quem = mascara_de(&self.projeto.camadas, c);
        let quem_nome = quem.map(|q| self.projeto.camadas[q].nome.clone());
        let baixo: Vec<(usize, u64, String)> = (0..c).rev().filter(|&i| self.projeto.camadas[i].mascara.is_none()).map(|i| (i, self.projeto.camadas[i].id, self.projeto.camadas[i].nome.clone())).collect();
        let com_camera = self.camera_da_cena();
        let (mut nova, mut usar, mut sair, mut alvo, mut fora, mut mais) = (distancia, None, false, None, None, false);
        let mut lugares: Vec<(&'static str, egui::Pos2)> = Vec::new();
        let fechar = folha(ctx, "ficha_da_camada", false, |ui, largura| {
            let (_, x) = cabecalho(ui, largura, &if ["Camada", "Layer"].iter().any(|c| nome.starts_with(c)) { nome.clone() } else { tf!("Camada {nome}", nome = nome) }, false);
            let botao = |ui: &mut Ui, texto: &str, l: f32, ligado: bool| ui.add(egui::Button::new(egui::RichText::new(crate::idioma::tr(&texto)).size(15.0).color(if ligado { Color32::BLACK } else { TEXTO })).min_size(vec2(l, 44.0)).corner_radius(12).fill(if ligado { DESTAQUE } else { PAINEL_CLARO }));
            if com_camera {
                let atual = match distancia {
                    Distancia::Normal => 0,
                    Distancia::Longe(_) => 1,
                    Distancia::Tela => 2,
                };
                let y = ui.cursor().min;
                for (k, n) in ["Normal", t!("Profundidade"), t!("Fixa na tela")].into_iter().enumerate() {
                    lugares.push((n, y + vec2(largura * (k as f32 + 0.5) / 3.0, 20.0)));
                }
                if let Some(k) = segmento(ui, largura, &["Normal", t!("Profundidade"), t!("Fixa na tela")], atual) {
                    nova = [Distancia::Normal, Distancia::Longe(0.5), Distancia::Tela][k];
                }
                if let Distancia::Longe(q) = distancia {
                    let mut v = q;
                    barra(ui, largura, t!("Anda"), &mut v, 0.0..=1.0, 100.0, "%", 0.5);
                    if v != q {
                        nova = Distancia::Longe(v);
                    }
                }
                frase(ui, [t!("Anda junto com a cena, como hoje."), t!("Anda mais devagar que a cena, como uma montanha lá no fundo."), t!("Não sai do lugar no vídeo. Bom para título, logo e placar.")][atual]);
                ui.add_space(4.0);
            }
            if let Some(q) = &quem_nome {
                frase(ui, &tf!("Recortada por {q}.", q = q));
                let r = botao(ui, t!("Tirar da máscara"), largura, false);
                lugares.push((t!("Tirar da máscara"), r.rect.center()));
                sair = r.clicked();
            } else {
                let r = botao(ui, if mascara.is_some() { t!("É uma máscara") } else { t!("Usar como máscara") }, largura, mascara.is_some());
                lugares.push((t!("Usar como máscara"), r.rect.center()));
                if r.clicked() {
                    usar = Some(mascara.is_none());
                }
            }
            if let Some(m) = &mascara {
                frase(ui, t!("Quem ela recorta:"));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for (i, id, n) in &baixo {
                        let sim = m.camadas.contains(id);
                        let texto: String = n.chars().take(18).collect();
                        if ui.add(egui::Button::new(egui::RichText::new(crate::idioma::tr(&texto)).size(14.5).color(if sim { Color32::BLACK } else { TEXTO })).min_size(vec2(0.0, 40.0)).corner_radius(20).fill(if sim { DESTAQUE } else { PAINEL_CLARO })).clicked() {
                            alvo = Some((*i, !sim));
                        }
                    }
                });
                let y = ui.cursor().min;
                for (k, n) in [t!("Mostrar dentro"), t!("Mostrar fora")].into_iter().enumerate() {
                    lugares.push((n, y + vec2(largura * (k as f32 + 0.5) / 2.0, 20.0)));
                }
                fora = ui.push_id("dentro ou fora", |ui| segmento(ui, largura, &[t!("Mostrar dentro"), t!("Mostrar fora")], m.fora as usize)).inner;
                frase(ui, t!("A forma laranja só aparece enquanto você mexe nela. No play e no vídeo, some."));
            } else if quem.is_none() {
                frase(ui, t!("O desenho dela vira um recorte para a camada de baixo."));
            }
            let r = botao(ui, t!("Nome, olho, cadeado e mesclagem"), largura, false);
            lugares.push(("todas as camadas", r.rect.center()));
            mais = r.clicked();
            x
        });
        self.linhas.lugares.botoes.extend(lugares);
        if nova != distancia {
            // a barrinha inteira é um passo só do desfazer
            if self.camadas_antes.is_none() {
                self.camadas_antes = Some(self.projeto.camadas.clone());
            }
            self.projeto.camadas[c].distancia = nova;
            self.recompor = true;
        }
        if !ctx.input(|i| i.pointer.any_down()) || fechar {
            if let Some(antes) = self.camadas_antes.take_if(|_| !self.painel_camadas) {
                if antes != self.projeto.camadas {
                    self.historico.registrar(clipbook_nucleo::Mudanca::Estrutura { antes, depois: self.projeto.camadas.clone() });
                    self.mudou_estrutura(self.agora);
                }
            }
        }
        if usar == Some(true) && baixo.is_empty() {
            self.aviso_pendente = Some(t!("Não há camada embaixo desta para recortar").into());
        } else if let Some(sim) = usar {
            self.estrutura(self.agora, |p| p.usar_como_mascara(c, sim));
        }
        if let Some(q) = quem.filter(|_| sair) {
            self.estrutura(self.agora, |p| p.recortar(q, c, false));
        }
        if let Some((i, sim)) = alvo {
            self.estrutura(self.agora, |p| p.recortar(c, i, sim));
        }
        if let Some(k) = fora {
            self.estrutura(self.agora, |p| {
                if let Some(m) = &mut p.camadas[c].mascara {
                    m.fora = k == 1;
                }
            });
        }
        if fechar || mais {
            self.ficha = false;
        }
        if mais {
            (self.painel_camadas, self.camada_config) = (true, Some(c));
        }
    }
}
