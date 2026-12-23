//! "Exportar spritesheet" (relatório 1.0, seção 14): a folha pronta, a animação tocando lida só
//! da folha e das medidas (como o jogo faz), as opções e o botão de exportar.

use std::sync::Arc;

use clipbook_video::spritesheet::{gerar, zip_da_folha, Folha, FormatoFolha, OpcoesFolha};
use eframe::egui::{self, pos2, vec2, Color32, Id, Rect, Sense, TextureHandle, Ui};

use super::super::Editor;
use crate::pecas::{botao_largo, linha_chave, segmentos};
use crate::tema::*;

#[derive(Default)]
pub(in super::super) struct EstadoFolha {
    pub ids: Vec<u64>,
    opcoes: Option<OpcoesFolha>,
    /// A folha gerada, e com que opções.
    feita: Option<(OpcoesFolha, Arc<Folha>)>,
    textura: Option<TextureHandle>,
    /// A animação que toca no quadrinho.
    qual: usize,
    ver_arquivo: bool,
    nome: Option<String>,
}

impl EstadoFolha {
    pub fn para(ids: Vec<u64>) -> Self {
        Self { ids, ..Default::default() }
    }
}

impl Editor {
    /// Pasta dos exportados: ao lado da dos projetos.
    fn pasta_exportados(&self) -> std::path::PathBuf {
        self.dir.parent().and_then(|p| p.parent()).map_or_else(|| self.dir.clone(), |r| r.join("exportados"))
    }

    /// Conteúdo da página. `true` = fechar a folha do menu.
    pub(in super::super) fn pagina_spritesheet(&mut self, ui: &mut Ui, largura: f32, altura_max: f32) -> bool {
        let ctx = ui.ctx().clone();
        let mut o = self.simbolos.folha.opcoes.unwrap_or_default();
        let ids: Vec<u64> = self.simbolos.folha.ids.iter().copied().filter(|&i| self.projeto.simbolo(i).is_some()).collect();
        if ids.is_empty() {
            ui.label(egui::RichText::new(t!("Marque os symbols na Biblioteca.")).color(TEXTO_FRACO));
            return false;
        }
        // a folha só é feita de novo quando as opções mudam (o formato não muda a imagem)
        let chave = OpcoesFolha { formato: FormatoFolha::Sparrow, ..o };
        if self.simbolos.folha.feita.as_ref().is_none_or(|f| f.0 != chave) {
            let f = Arc::new(gerar(&self.projeto, &ids, &o));
            let img = egui::ColorImage::from_rgba_unmultiplied([f.largura as usize, f.altura as usize], &f.px);
            self.simbolos.folha.textura = Some(ctx.load_texture("spritesheet", img, egui::TextureOptions::NEAREST));
            self.simbolos.folha.feita = Some((chave, f));
        }
        let folha = self.simbolos.folha.feita.as_ref().unwrap().1.clone();
        let tex = self.simbolos.folha.textura.clone().unwrap();
        let nomes: Vec<String> = ids.iter().filter_map(|&i| self.projeto.simbolo(i).map(|s| s.nome.clone())).collect();
        let qual = self.simbolos.folha.qual % nomes.len();
        let mut mudou = false;
        let mut exportar = false;
        egui::ScrollArea::vertical().max_height(altura_max).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 9.0;
            // a folha e o bonequinho
            let (linha, _) = ui.allocate_exact_size(vec2(largura, 176.0), Sense::hover());
            let lado = Rect::from_min_size(linha.min, vec2(largura - 136.0, 176.0));
            let boneco = Rect::from_min_max(pos2(lado.max.x + 8.0, linha.min.y), linha.max);
            for r in [lado, boneco] {
                xadrez(ui.painter(), r);
            }
            let z = (lado.width() / folha.largura as f32).min(lado.height() / folha.altura as f32);
            let img = Rect::from_center_size(lado.center(), vec2(folha.largura as f32 * z, folha.altura as f32 * z));
            ui.painter().image(tex.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            let resp = ui.interact(boneco, Id::unique("trocar animação"), Sense::click());
            self.linhas.lugares.botoes.insert("trocar animação", boneco.center());
            if resp.clicked() {
                self.simbolos.folha.qual = (qual + 1) % nomes.len();
            }
            let quadros: Vec<_> = folha.entradas.iter().filter(|e| e.nome.len() == nomes[qual].len() + 4 && e.nome.starts_with(&nomes[qual])).collect();
            if !quadros.is_empty() {
                let fps = if o.para_24 { 24.0 } else { self.projeto.fps.max(1) as f64 };
                let e = quadros[(self.agora * fps) as usize % quadros.len()];
                let caixa = boneco.shrink(8.0);
                let z = (caixa.width() / e.fw.max(1) as f32).min(caixa.height() / e.fh.max(1) as f32);
                let base = caixa.center() - vec2(e.fw as f32 * z, e.fh as f32 * z) / 2.0;
                if e.w > 0 {
                    let (fw, fh) = (folha.largura as f32, folha.altura as f32);
                    let uv = Rect::from_min_size(pos2(e.x as f32 / fw, e.y as f32 / fh), vec2(e.w as f32 / fw, e.h as f32 / fh));
                    let onde = Rect::from_min_size(base + vec2(e.dx as f32 * z, e.dy as f32 * z), vec2(e.w as f32 * z, e.h as f32 * z));
                    ui.painter().image(tex.id(), onde, uv, Color32::WHITE);
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(30));
            }
            ui.horizontal(|ui| {
                let n = folha.entradas.len();
                ui.label(egui::RichText::new(tf!("{} × {} · {} desenhos para {n} frames", folha.largura, folha.altura, folha.unicos, n = n)).size(13.0).color(TEXTO_FRACO));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(&nomes[qual]).size(13.0).color(TEXTO));
                });
            });
            let mut k = (o.formato == FormatoFolha::Json) as usize;
            if segmentos(ui, Id::unique("ss formato"), largura, &[t!("Sparrow v2"), t!("JSON")], &mut k) {
                o.formato = [FormatoFolha::Sparrow, FormatoFolha::Json][k];
                mudou = true;
            }
            mudou |= linha_chave(ui, largura, t!("Alinhar as poses"), t!("o personagem não pula ao trocar de animação"), &mut o.alinhar);
            mudou |= linha_chave(ui, largura, t!("Para 24 fps"), t!("a velocidade do FNF; a imagem não aumenta"), &mut o.para_24);
            ui.horizontal(|ui| {
                ui.add_sized(vec2(76.0, 46.0), egui::Label::new(t!("Tamanho")).selectable(false));
                let mut k = [1.0, 0.75, 0.5].iter().position(|&e| e == o.escala).unwrap_or(0);
                if segmentos(ui, Id::unique("ss tamanho"), largura - 84.0, &["100%", "75%", "50%"], &mut k) {
                    o.escala = [1.0, 0.75, 0.5][k];
                    mudou = true;
                }
            });
            for (curto, comprido) in &folha.confunde {
                aviso(ui, largura, &tf!("No jogo, use \"{curto}0\" como prefixo. Sem o 0 no fim, ele mistura com \"{comprido}\".", curto = curto, comprido = comprido));
            }
            if folha.grande_demais() {
                aviso(ui, largura, t!("A imagem passa de 4096 de lado: celulares mais fracos podem não abrir. Tente 75% ou 50%."));
            }
            let nome = self.simbolos.folha.nome.get_or_insert_with(|| clipbook_video::nome_de_arquivo(&nomes[0].split(' ').next().unwrap_or("symbols").to_lowercase())).clone();
            let mut novo = nome.clone();
            self.teclado.campo(ui, Id::unique("ss nome"), &mut novo, t!("Nome dos arquivos"), false, false);
            if novo != nome {
                self.simbolos.folha.nome = Some(novo);
            }
            let ext = o.formato.extensao();
            let ver = self.simbolos.folha.ver_arquivo;
            if botao_largo(ui, largura, &tf!("{} o arquivo {nome}.{ext}", if ver { t!("Esconder") } else { t!("Ver") }, nome = nome, ext = ext), false, false, true).clicked() {
                self.simbolos.folha.ver_arquivo = !ver;
            }
            if ver {
                let texto: String = folha.texto(o.formato, &nome, o.escala).lines().take(60).collect::<Vec<_>>().join("\n");
                egui::Frame::NONE.fill(FUNDO).corner_radius(12).inner_margin(10).show(ui, |ui| {
                    ui.set_width(largura - 20.0);
                    ui.add(egui::Label::new(egui::RichText::new(texto).monospace().size(10.5).color(TEXTO_FRACO)).wrap());
                });
            }
        });
        self.simbolos.folha.opcoes = Some(o);
        let nome = self.simbolos.folha.nome.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "symbols".into());
        let nome = clipbook_video::nome_de_arquivo(&nome);
        ui.add_space(4.0);
        if botao_largo(ui, largura, &tf!("Exportar {nome}.png + {nome}.{}", o.formato.extensao(), nome = nome), true, false, true).clicked() {
            exportar = true;
        }
        if mudou {
            ctx.request_repaint();
        }
        if exportar {
            let destino = self.pasta_exportados().join(format!("{nome}_spritesheet.zip"));
            let feito = zip_da_folha(&folha, o.formato, &nome, o.escala).map_err(|e| e.to_string()).and_then(|z| {
                let _ = std::fs::create_dir_all(self.pasta_exportados());
                std::fs::write(&destino, z).map_err(|e| e.to_string())
            });
            self.aviso_pendente = Some(match feito {
                Err(e) => tf!("Não foi possível exportar: {e}", e = e),
                Ok(()) if self.teclado.chamar_java("salvarSpritesheet", &destino.to_string_lossy(), "") => t!("Salvando em Downloads/ClipBook…").into(),
                Ok(()) => tf!("Salvo em {}", destino.display()),
            });
            return true;
        }
        false
    }
}

fn xadrez(p: &egui::Painter, r: Rect) {
    p.rect_filled(r, 12, Color32::from_gray(58));
    let l = 10.0;
    let p = p.with_clip_rect(r.shrink(1.0));
    let (nx, ny) = ((r.width() / l) as i32 + 1, (r.height() / l) as i32 + 1);
    for y in 0..ny {
        for x in (y % 2..nx).step_by(2) {
            p.rect_filled(Rect::from_min_size(r.min + vec2(x as f32 * l, y as f32 * l), vec2(l, l)), 0, Color32::from_gray(74));
        }
    }
}

fn aviso(ui: &mut Ui, largura: f32, texto: &str) {
    egui::Frame::NONE.fill(AMBAR.gamma_multiply(0.16)).corner_radius(12).inner_margin(10).show(ui, |ui| {
        ui.set_width(largura - 20.0);
        ui.add(egui::Label::new(egui::RichText::new(crate::idioma::tr(&texto)).size(13.5).color(AMBAR)).wrap());
    });
}
