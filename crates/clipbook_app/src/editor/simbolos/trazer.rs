//! Trazer symbols de outro projeto: escolher o projeto, marcar os symbols e, se houver nomes
//! repetidos, dizer o que fazer. O projeto de origem não muda.

use std::collections::{BTreeSet, HashMap};

use clipbook_nucleo::{Projeto, Repetido};
use clipbook_render::Cache;
use eframe::egui::{self, pos2, vec2, Align2, Color32, ColorImage, FontId, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui};

use super::super::Editor;
use super::{botao_largo, folha, largo, UV};
use crate::armazenamento::{ler_capa, listar_em, InfoProjeto};
use crate::icones::{self, Icone};
use crate::tema::*;

pub(in super::super) struct Trazer {
    projetos: Vec<(InfoProjeto, Option<TextureHandle>)>,
    aberto: Option<Aberto>,
    /// Pasta daqui para onde eles vão.
    pasta: Option<u64>,
}

struct Aberto {
    projeto: Projeto,
    cache: Cache,
    minis: HashMap<u64, TextureHandle>,
    marcados: BTreeSet<u64>,
    perguntar: bool,
}

impl Editor {
    pub(super) fn abrir_trazer(&mut self, ctx: &egui::Context, pasta: Option<u64>) {
        let lista = self.dir.parent().map(listar_em).unwrap_or_default();
        let projetos = lista
            .into_iter()
            .filter(|p| p.dir != self.dir)
            .map(|p| {
                let capa = ler_capa(&p.dir).map(|d| ctx.load_texture("capa_trazer", ColorImage::from_rgba_unmultiplied([d.largura as usize, d.altura as usize], &d.px()), TextureOptions::LINEAR));
                (p, capa)
            })
            .collect();
        self.simbolos.trazer = Some(Trazer { projetos, aberto: None, pasta });
    }

    /// Roteiro de teste: marca todos os symbols do projeto aberto.
    pub fn trazer_teste(&mut self) {
        if let Some(a) = self.simbolos.trazer.as_mut().and_then(|t| t.aberto.as_mut()) {
            a.marcados = a.projeto.simbolos.iter().map(|s| s.id).collect();
        }
    }

    /// O voltar do celular: a pergunta, o projeto aberto, a janela.
    pub(in super::super) fn voltar_trazer(&mut self) -> bool {
        let Some(t) = &mut self.simbolos.trazer else { return false };
        match &mut t.aberto {
            Some(a) if a.perguntar => a.perguntar = false,
            Some(_) => t.aberto = None,
            None => self.simbolos.trazer = None,
        }
        true
    }

    pub(in super::super) fn janela_trazer(&mut self, ctx: &egui::Context) {
        let Some(mut t) = self.simbolos.trazer.take() else { return };
        let altura = ctx.content_rect().height() * 0.52;
        let (mut voltar, mut trazer) = (false, None);
        let fechar = match &mut t.aberto {
            None => {
                let mut abrir = None;
                let fechar = folha(ctx, "trazer_projeto", false, |ui, largura| {
                    let (v, x) = super::super::menu::cabecalho(ui, largura, t!("Trazer de outro projeto"), true);
                    voltar = v;
                    if t.projetos.is_empty() {
                        ui.label(egui::RichText::new(t!("Não há outro projeto neste celular.")).color(TEXTO_FRACO));
                        ui.add_space(20.0);
                    }
                    egui::ScrollArea::vertical().max_height(altura).auto_shrink([false, true]).show(ui, |ui| {
                        for (n, (p, capa)) in t.projetos.iter().enumerate() {
                            let (r, resp) = ui.allocate_exact_size(vec2(largura, 62.0), Sense::click());
                            let pt = ui.painter();
                            pt.rect_filled(r, 12, FUNDO);
                            let foto = Rect::from_min_size(r.min + vec2(6.0, 6.0), vec2(80.0, 50.0));
                            pt.rect_filled(foto, 7, PAPEL);
                            if let Some(c) = capa {
                                let e = (foto.width() / c.resolution_vec2().x).min(foto.height() / c.resolution_vec2().y);
                                pt.image(c.id(), Rect::from_center_size(foto.center(), c.resolution_vec2() * e), UV, Color32::WHITE);
                            }
                            let g = super::super::linhas::nome_cortado(pt, &p.nome, largura - 110.0, TEXTO);
                            pt.galley(pos2(foto.max.x + 10.0, r.min.y + 13.0), g, TEXTO);
                            pt.text(pos2(foto.max.x + 10.0, r.max.y - 17.0), Align2::LEFT_CENTER, tf!("{} frames · {} fps", p.frames, p.fps), FontId::proportional(12.5), TEXTO_FRACO);
                            if n == 0 {
                                self.linhas.lugares.botoes.insert("trazer projeto 1", r.center());
                            }
                            if resp.clicked() {
                                abrir = Some(p.dir.clone());
                            }
                        }
                    });
                    x
                });
                if let Some(dir) = abrir {
                    match clipbook_arquivo::carregar_pasta(&dir) {
                        Ok((p, _)) if p.simbolos.is_empty() => self.aviso_pendente = Some(t!("Esse projeto não tem symbols.").into()),
                        Ok((projeto, _)) => t.aberto = Some(Aberto { projeto, cache: Cache::default(), minis: HashMap::new(), marcados: BTreeSet::new(), perguntar: false }),
                        Err(e) => self.aviso_pendente = Some(tf!("Não deu para abrir esse projeto: {e}", e = e)),
                    }
                }
                fechar
            }
            Some(a) if a.perguntar => {
                let ids: Vec<u64> = a.marcados.iter().copied().collect();
                let nomes = self.projeto.nomes_repetidos(&a.projeto, &ids);
                let fechar = folha(ctx, "trazer_repetidos", false, |ui, largura| {
                    let (v, x) = super::super::menu::cabecalho(ui, largura, t!("Já existe aqui"), true);
                    voltar = v;
                    let quais = nomes.iter().take(4).cloned().collect::<Vec<_>>().join(", ") + if nomes.len() > 4 { "…" } else { "" };
                    ui.label(egui::RichText::new(tf!("{quais}: este projeto já tem symbol com esse nome. O que fazer?", quais = quais)).size(15.0));
                    ui.add_space(4.0);
                    for (nome, frase, r) in [
                        (t!("Ficar com os dois"), t!("O que vem ganha outro nome."), Repetido::FicarComOsDois),
                        (t!("Manter o daqui"), t!("Não traz o repetido."), Repetido::UsarODaqui),
                        (t!("Trocar pelo que vem"), t!("Muda em todos os frames que usam ele."), Repetido::Trocar),
                    ] {
                        let (q, resp) = ui.allocate_exact_size(vec2(largura, 56.0), Sense::click());
                        let primeiro = r == Repetido::FicarComOsDois;
                        ui.painter().rect_filled(q, 13, if primeiro { DESTAQUE } else { PAINEL_CLARO });
                        let (c, f) = if primeiro { (Color32::BLACK, Color32::from_black_alpha(190)) } else { (TEXTO, TEXTO_FRACO) };
                        ui.painter().text(q.center() - vec2(0.0, 9.0), Align2::CENTER_CENTER, crate::idioma::tr(&nome), FontId::proportional(16.0), c);
                        ui.painter().text(q.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER, crate::idioma::tr(&frase), FontId::proportional(12.5), f);
                        self.linhas.lugares.botoes.insert(nome, q.center());
                        if resp.clicked() {
                            trazer = Some(r);
                        }
                    }
                    x
                });
                if std::mem::take(&mut voltar) {
                    a.perguntar = false;
                }
                fechar
            }
            Some(a) => {
                let mut pedir = false;
                let fechar = folha(ctx, "trazer_symbols", false, |ui, largura| {
                    let nome = a.projeto.nome.clone();
                    let (v, x) = super::super::menu::cabecalho(ui, largura, &nome, true);
                    voltar = v;
                    let todos = a.marcados.len() == a.projeto.simbolos.len();
                    if ui.add(egui::Button::new(if todos { t!("Desmarcar todos") } else { t!("Marcar todos") }).corner_radius(11).fill(PAINEL_CLARO)).clicked() {
                        a.marcados = if todos { BTreeSet::new() } else { a.projeto.simbolos.iter().map(|s| s.id).collect() };
                    }
                    egui::ScrollArea::vertical().max_height(altura).auto_shrink([false, true]).show(ui, |ui| a.grade(ctx, ui, largura));
                    ui.label(egui::RichText::new(t!("Os symbols de dentro vêm junto. O outro projeto não muda.")).size(13.0).color(TEXTO_FRACO));
                    let n = a.marcados.len();
                    let b = botao_largo(&if n == 0 { t!("Marque os que quer trazer").into() } else { tf!("Trazer {n}", n = n) }, largura);
                    let r = ui.add_enabled_ui(n > 0, |ui| largo(ui, b)).inner;
                    self.linhas.lugares.botoes.insert("trazer marcados", r.rect.center());
                    pedir = r.clicked();
                    x
                });
                if pedir {
                    let ids: Vec<u64> = a.marcados.iter().copied().collect();
                    if self.projeto.nomes_repetidos(&a.projeto, &ids).is_empty() {
                        trazer = Some(Repetido::FicarComOsDois);
                    } else {
                        a.perguntar = true;
                    }
                }
                if std::mem::take(&mut voltar) {
                    t.aberto = None;
                }
                fechar
            }
        };
        if let (Some(r), Some(a)) = (trazer, &t.aberto) {
            let ids: Vec<u64> = a.marcados.iter().copied().collect();
            let antes = self.projeto.simbolos.len();
            let vieram = self.historico.tudo(&mut self.projeto, |p| p.trazer_simbolos(&a.projeto, &ids, r, t.pasta));
            self.simbolos.limpar();
            self.mudou_estrutura(self.agora);
            self.recompor = true;
            let novos = self.projeto.simbolos.len() - antes;
            self.aviso_pendente = Some(match (novos, r) {
                (1, _) => t!("1 symbol entrou na Biblioteca").into(),
                (0, Repetido::Trocar) => t!("Trocado em todos os frames").into(),
                (0, _) => t!("Nada novo: os daqui continuam").into(),
                (n, _) => tf!("{n} symbols entraram na Biblioteca", n = n),
            });
            if let Some(&id) = vieram.first() {
                self.simbolos.biblioteca.mostrar(id, t.pasta);
            }
            return;
        }
        if !fechar && !voltar {
            self.simbolos.trazer = Some(t);
        }
    }
}

impl Aberto {
    fn grade(&mut self, ctx: &egui::Context, ui: &mut Ui, largura: f32) {
        const VAO: f32 = 8.0;
        let l = (largura - VAO * 2.0) / 3.0;
        ui.spacing_mut().item_spacing = vec2(VAO, VAO);
        let lista: Vec<(u64, String)> = self.projeto.simbolos.iter().map(|s| (s.id, s.nome.clone())).collect();
        for trio in lista.chunks(3) {
            ui.horizontal(|ui| {
                for (id, nome) in trio {
                    let (r, resp) = ui.allocate_exact_size(vec2(l, l * 0.8 + 24.0), Sense::click());
                    if resp.clicked() && !self.marcados.remove(id) {
                        self.marcados.insert(*id);
                    }
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let marcado = self.marcados.contains(id);
                    let t = self.minis.entry(*id).or_insert_with(|| {
                        let px = clipbook_render::miniatura_do_simbolo(&self.projeto, &self.cache, *id, 0, 160);
                        ctx.load_texture("mini_trazer", ColorImage::from_rgba_unmultiplied([160, 160], &px), TextureOptions::LINEAR)
                    });
                    let p = ui.painter();
                    p.rect_filled(r, 12, if marcado { PAINEL_CLARO } else { FUNDO });
                    let foto = Rect::from_min_size(r.min + vec2(4.0, 4.0), vec2(l - 8.0, l * 0.8 - 4.0));
                    p.rect_filled(foto, 9, PAPEL);
                    let lado = foto.height().min(foto.width());
                    p.image(t.id(), Rect::from_center_size(foto.center(), vec2(lado, lado)), UV, Color32::WHITE);
                    let g = super::super::linhas::nome_cortado(p, nome, l - 12.0, TEXTO);
                    p.galley(pos2(r.min.x + 6.0, r.max.y - 20.0), g, TEXTO);
                    if marcado {
                        p.rect_stroke(r, 12, Stroke::new(2.5, DESTAQUE), StrokeKind::Inside);
                        let c = r.right_top() + vec2(-15.0, 15.0);
                        p.circle_filled(c, 10.0, DESTAQUE);
                        icones::desenhar(p, icones::area(c, 13.0), Icone::Certo, Color32::BLACK);
                    }
                }
            });
        }
    }
}
