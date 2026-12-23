//! A Biblioteca: todos os symbols do projeto.

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Rect, Sense, Stroke, StrokeKind, Ui};

use super::super::menu::{cabecalho, Pagina};
use super::super::Editor;
use super::{botao_largo, folha, largo, Janela, Nomear, AZUL, UV, VERMELHO};
use crate::icones::{self, Icone};
use crate::tema::*;

#[derive(Default)]
pub(in super::super) struct Biblioteca {
    busca: String,
    sem_uso: bool,
    escolhido: Option<u64>,
    /// Aberta pelo "Trocar symbol" da instância escolhida.
    trocar: bool,
    /// Escolhendo o symbol de uma camada Tweening nova.
    pub para_tween: bool,
    /// Pergunta antes de apagar.
    apagar: Option<u64>,
    /// Pasta aberta.
    pasta: Option<u64>,
    /// Escolhendo a pasta deste symbol.
    mover: Option<u64>,
    /// Pergunta antes de apagar a pasta.
    apagar_pasta: Option<u64>,
    /// Aberta pela gaveta: o "voltar" fecha, em vez de ir para as Opções.
    pub direto: bool,
    /// Marcando vários (Selecionar, ou segurar um symbol), na ordem em que foram marcados.
    pub marca: Option<Vec<u64>>,
    /// Mover e Apagar valem para todos os marcados.
    varios: bool,
}

impl Biblioteca {
    /// Um passo para trás por dentro dela: a pergunta, os marcados, a pasta. O symbol escolhido não
    /// conta: sempre há um, e soltá-lo prenderia o voltar aqui.
    pub fn voltar(&mut self) -> bool {
        let pergunta = self.apagar.take().is_some() | self.apagar_pasta.take().is_some() | self.mover.take().is_some();
        if pergunta || self.marca.take().is_some() {
            return true;
        }
        let dentro = self.pasta.is_some() || self.sem_uso || !self.busca.is_empty();
        self.abrir_pasta(None);
        dentro
    }

    pub(super) fn abrir_pasta(&mut self, id: Option<u64>) {
        (self.pasta, self.escolhido, self.sem_uso) = (id, None, false);
        self.busca.clear();
    }

    pub(super) fn mostrar(&mut self, simbolo: u64, pasta: Option<u64>) {
        self.abrir_pasta(pasta);
        self.escolhido = Some(simbolo);
    }
}

impl Editor {
    /// "Pasta 1", "Pasta 2"... a primeira que não existe.
    pub(super) fn pasta_livre(&self) -> String {
        (1..).map(|n| tf!("Pasta {n}", n = n)).find(|n| self.projeto.pastas.iter().all(|p| p.nome != *n)).unwrap()
    }

    pub(in super::super) fn abrir_biblioteca(&mut self) {
        self.confirmar_selecao();
        self.soltar_simbolo();
        self.simbolos.biblioteca = Biblioteca { direto: true, ..Default::default() };
        (self.menu_aberto, self.menu_pagina) = (true, Pagina::Biblioteca);
    }

    pub(in super::super) fn abrir_troca(&mut self) {
        self.simbolos.biblioteca = Biblioteca { direto: true, trocar: true, ..Default::default() };
        (self.menu_aberto, self.menu_pagina) = (true, Pagina::Biblioteca);
    }

    pub(in super::super) fn abrir_para_tweening(&mut self) {
        self.simbolos.biblioteca = Biblioteca { direto: true, trocar: true, para_tween: true, ..Default::default() };
        (self.menu_aberto, self.menu_pagina) = (true, Pagina::Biblioteca);
    }

    /// Conteúdo da página, dentro da folha do menu. `true` = fechar a folha.
    pub(in super::super) fn pagina_biblioteca(&mut self, ui: &mut Ui, largura: f32, altura_max: f32) -> bool {
        let ctx = ui.ctx().clone();
        let dentro = self.dentro_de_simbolo();
        let trocar = self.simbolos.biblioteca.trocar;
        // fora da Biblioteca, só o botão Novo e o filtro
        let usos = self.projeto.usos_dos_simbolos();
        let mut novo = false;
        let mut busca = std::mem::take(&mut self.simbolos.biblioteca.busca);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let resto = if trocar || dentro { 0.0 } else { 86.0 };
            ui.allocate_ui(vec2(largura - resto, 44.0), |ui| {
                self.teclado.campo(ui, Id::unique("busca_symbols"), &mut busca, t!("Procurar"), false, false);
            });
            if resto > 0.0 {
                let r = ui.add(egui::Button::new(egui::RichText::new(t!("+ Novo")).strong().color(Color32::BLACK)).fill(DESTAQUE).corner_radius(12).min_size(vec2(80.0, 42.0)));
                novo = r.clicked();
            }
        });
        let b = &mut self.simbolos.biblioteca;
        b.busca = busca;
        if !trocar && !dentro {
            if let Some(k) = super::segmento(ui, largura, &[t!("Todos"), t!("Sem uso")], b.sem_uso as usize) {
                b.sem_uso = k == 1;
            }
        }
        let marcando = !trocar && !dentro && !b.para_tween;
        if marcando {
            let n = b.marca.as_ref().map(|m| m.len());
            let todos: Vec<u64> = self.projeto.simbolos.iter().map(|s| s.id).collect();
            ui.horizontal(|ui| {
                ui.set_min_height(40.0);
                let frase = match n {
                    None => t!("os symbols do projeto").to_string(),
                    Some(1) => t!("1 escolhido").into(),
                    Some(n) => tf!("{n} escolhidos", n = n),
                };
                ui.label(egui::RichText::new(crate::idioma::tr(&frase)).color(TEXTO_FRACO));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.add(egui::Button::new(egui::RichText::new(if n.is_some() { t!("Cancelar") } else { t!("Selecionar") }).color(if n.is_some() { TEXTO } else { SOBRE_DESTAQUE })).fill(if n.is_some() { PAINEL_CLARO } else { DESTAQUE }).corner_radius(12).min_size(vec2(0.0, 40.0)));
                    self.linhas.lugares.botoes.insert("bib selecionar", r.rect.center());
                    if r.clicked() {
                        b.marca = if n.is_some() { None } else { Some(Vec::new()) };
                    }
                    if let Some(n) = n {
                        let tudo = n == todos.len();
                        let r = ui.add(egui::Button::new(if tudo { t!("Nenhum") } else { t!("Todos") }).fill(PAINEL_CLARO).corner_radius(12).min_size(vec2(0.0, 40.0)));
                        self.linhas.lugares.botoes.insert("bib todos", r.rect.center());
                        if r.clicked() {
                            b.marca = Some(if tudo { Vec::new() } else { todos.clone() });
                        }
                    }
                });
            });
        }
        let procura = b.busca.trim().to_lowercase();
        let sem_uso = b.sem_uso;
        if b.pasta.is_some_and(|id| self.projeto.pastas.iter().all(|p| p.id != id)) {
            b.pasta = None; // um desfazer tirou a pasta
        }
        let aberta = b.pasta;
        // procurar e "Sem uso" olham em todas as pastas
        let em_todas = !procura.is_empty() || sem_uso;
        if !em_todas {
            self.pastas_da_biblioteca(ui, largura, aberta, trocar || dentro);
        }
        let dono = |s: &clipbook_nucleo::Simbolo| s.pasta.filter(|id| self.projeto.pastas.iter().any(|p| p.id == *id));
        let lista: Vec<(u64, String, u32)> = self
            .projeto
            .simbolos
            .iter()
            .filter(|s| (!sem_uso || !usos.contains_key(&s.id)) && (procura.is_empty() || s.nome.to_lowercase().contains(&procura)))
            .filter(|s| em_todas || dono(s) == aberta)
            .filter(|s| self.simbolos.niveis.iter().all(|n| n.simbolo != s.id))
            .map(|s| (s.id, s.nome.clone(), s.duracao()))
            .collect();
        let b = &mut self.simbolos.biblioteca;
        if !lista.iter().any(|s| Some(s.0) == b.escolhido) {
            b.escolhido = lista.first().map(|s| s.0);
        }
        let escolhido = b.escolhido;
        let marca = b.marca.clone();
        ui.add_space(4.0);
        if lista.is_empty() {
            let frase = if aberta.is_some() && !em_todas {
                t!("Esta pasta está vazia. Toque num symbol fora dela e em Mover.")
            } else if !self.projeto.simbolos.is_empty() && !em_todas {
                t!("Todos os symbols estão nas pastas.")
            } else if self.projeto.simbolos.is_empty() {
                t!("Ainda não há symbols. Contorne um desenho com o Laço e toque no botão verde da direita.")
            } else {
                t!("Nenhum symbol aqui.")
            };
            ui.add_space(20.0);
            ui.label(egui::RichText::new(crate::idioma::tr(&frase)).color(TEXTO_FRACO));
            ui.add_space(30.0);
        }
        const VAO: f32 = 8.0;
        let l = (largura - VAO * 2.0) / 3.0;
        let mut tocou = None;
        let mut segurou = None;
        egui::ScrollArea::vertical().max_height(altura_max).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(VAO, VAO);
            for trio in lista.chunks(3) {
                ui.horizontal(|ui| {
                    for (id, nome, n) in trio {
                        let (r, resp) = ui.allocate_exact_size(vec2(l, l * 0.82 + 40.0), Sense::click());
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        let marcado = marca.as_ref().map(|m| m.contains(id));
                        let este = marcado.unwrap_or(escolhido == Some(*id));
                        let p = ui.painter().clone();
                        p.rect_filled(r, 12, if este { PAINEL_CLARO } else { FUNDO });
                        let foto = Rect::from_min_size(r.min + vec2(4.0, 4.0), vec2(l - 8.0, l * 0.82 - 4.0));
                        p.rect_filled(foto, 9, PAPEL);
                        // o escolhido toca a animação
                        let q = if este && *n > 1 { (self.agora * self.projeto.fps.max(1) as f64) as u64 % *n as u64 } else { 0 };
                        if este && *n > 1 {
                            ctx.request_repaint_after(std::time::Duration::from_millis(33));
                        }
                        let t = self.mini_do_simbolo(&ctx, *id, q as u32);
                        let lado = foto.height().min(foto.width());
                        p.image(t.id(), Rect::from_center_size(foto.center(), vec2(lado, lado)), UV, Color32::WHITE);
                        if *n > 1 {
                            let g = p.layout_no_wrap(tf!("{n} frames", n = n), FontId::proportional(11.0), Color32::WHITE);
                            let s = Rect::from_min_size(foto.left_bottom() + vec2(4.0, -20.0), g.size() + vec2(10.0, 4.0));
                            p.rect_filled(s, 7, AZUL);
                            p.galley(s.min + vec2(5.0, 2.0), g, Color32::WHITE);
                        }
                        let g = super::super::linhas::nome_cortado(&p, nome, l - 12.0, TEXTO);
                        p.galley(pos2(r.min.x + 6.0, r.max.y - 37.0), g, TEXTO);
                        let u = usos.get(id).copied().unwrap_or(0);
                        let uso = match u {
                            0 => t!("sem uso").into(),
                            1 => t!("usado 1 vez").into(),
                            _ => tf!("usado {u} vezes", u = u),
                        };
                        p.text(pos2(r.min.x + 6.0, r.max.y - 11.0), Align2::LEFT_CENTER, uso, FontId::proportional(11.5), TEXTO_FRACO);
                        if este {
                            p.rect_stroke(r, 12, Stroke::new(2.0, DESTAQUE), StrokeKind::Inside);
                        }
                        // marcando: a bolinha do canto
                        if let Some(m) = marcado {
                            let c = foto.right_top() + vec2(-13.0, 13.0);
                            p.circle_filled(c, 10.0, if m { DESTAQUE } else { Color32::from_black_alpha(110) });
                            p.circle_stroke(c, 10.0, Stroke::new(1.5, if m { DESTAQUE } else { Color32::WHITE }));
                            if m {
                                icones::desenhar(&p, icones::area(c, 13.0), Icone::Certo, SOBRE_DESTAQUE);
                            }
                        }
                        if resp.long_touched() || resp.secondary_clicked() {
                            segurou = Some(*id);
                        } else if resp.clicked() {
                            tocou = Some(*id);
                        }
                    }
                });
            }
        });
        let b = &mut self.simbolos.biblioteca;
        match (&mut b.marca, tocou, segurou) {
            // segurar um symbol começa a marcar
            (None, _, Some(id)) if marcando => b.marca = Some(vec![id]),
            (Some(m), Some(id), _) => {
                if let Some(k) = m.iter().position(|&x| x == id) {
                    m.remove(k);
                } else {
                    m.push(id);
                }
            }
            (None, Some(id), _) => b.escolhido = Some(id),
            _ => {}
        }
        ui.add_space(6.0);
        if let Some(m) = self.simbolos.biblioteca.marca.clone() {
            let n = m.len();
            let r = largo(ui, botao_largo(&if n > 0 { tf!("Exportar spritesheet ({n})", n = n) } else { t!("Exportar spritesheet").into() }, largura));
            self.linhas.lugares.botoes.insert("exportar spritesheet", r.rect.center());
            if r.clicked() && n > 0 {
                self.simbolos.folha = super::folha_sprites::EstadoFolha::para(m.clone());
                self.menu_pagina = Pagina::Spritesheet;
                return false;
            }
            let mut acao = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let l = (largura - 6.0) / 2.0;
                for t in ["Mover", "Apagar"] {
                    let cor = if t == "Apagar" { VERMELHO } else { TEXTO };
                    let r = ui.add_enabled(n > 0, egui::Button::new(egui::RichText::new(crate::idioma::tr(&t)).size(14.5).color(cor)).min_size(vec2(l, 44.0)).corner_radius(12).fill(PAINEL_CLARO));
                    if r.clicked() {
                        acao = Some(t);
                    }
                }
            });
            let b = &mut self.simbolos.biblioteca;
            match acao {
                Some("Mover") => (b.mover, b.varios) = (m.first().copied(), true),
                Some("Apagar") => (b.apagar, b.varios) = (m.first().copied(), true),
                _ => {}
            }
            return false;
        }
        if novo {
            self.novo_simbolo();
            // nasce na pasta aberta
            if let Some(n) = self.simbolos.niveis.last().map(|n| n.simbolo) {
                self.projeto.mover_para_pasta(n, aberta);
            }
            return true;
        }
        let Some(id) = escolhido.filter(|_| tocou.is_none()) else { return false };
        let r = largo(ui, botao_largo(if self.simbolos.biblioteca.para_tween { t!("Usar nesta camada") } else if trocar { t!("Trocar por este") } else { t!("Colocar no frame") }, largura));
        self.linhas.lugares.botoes.insert("colocar", r.rect.center());
        if r.clicked() {
            if self.simbolos.biblioteca.para_tween {
                self.criar_tweening(id);
            } else if trocar {
                self.trocar_por(id);
            } else {
                self.colocar_simbolo(id);
            }
            return true;
        }
        if trocar || dentro {
            return false;
        }
        let mut acao = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.spacing_mut().button_padding.x = 2.0;
            let l = (largura - 20.0) / 5.0;
            for (t, lugar) in [("Editar", "bib editar"), ("Mover", "bib mover"), ("Renomear", "bib renomear"), ("Duplicar", "bib duplicar"), ("Apagar", "bib apagar")] {
                let cor = if t == "Apagar" { VERMELHO } else { TEXTO };
                let r = ui.add(egui::Button::new(egui::RichText::new(crate::idioma::tr(&t)).size(13.5).color(cor)).min_size(vec2(l, 44.0)).corner_radius(12).fill(PAINEL_CLARO));
                self.linhas.lugares.botoes.insert(lugar, r.rect.center());
                if r.clicked() {
                    acao = Some(t);
                }
            }
        });
        let nome = self.projeto.simbolo(id).map(|s| s.nome.clone()).unwrap_or_default();
        match acao {
            Some("Editar") => {
                self.abrir_da_biblioteca(id);
                return true;
            }
            Some("Mover") => self.simbolos.biblioteca.mover = Some(id),
            Some("Renomear") => self.simbolos.janela = Some(Janela::Nome(Nomear::Renomear(id), nome, true)),
            Some("Duplicar") => {
                let novo = self.projeto.nome_livre(&nome_base(&nome));
                let pasta = self.projeto.simbolo(id).and_then(|s| s.pasta);
                let copia = self.historico.tudo(&mut self.projeto, |p| {
                    let c = p.duplicar_simbolo(id, &novo);
                    c.iter().for_each(|&c| p.mover_para_pasta(c, pasta));
                    c
                });
                self.mudou_estrutura(self.agora);
                self.simbolos.biblioteca.escolhido = copia;
            }
            Some("Apagar") => self.simbolos.biblioteca.apagar = Some(id),
            _ => {}
        }
        false
    }

    /// As pastas, "Nova pasta" e "Trazer de outro projeto"; ou o nome da pasta aberta, para sair dela.
    fn pastas_da_biblioteca(&mut self, ui: &mut Ui, largura: f32, aberta: Option<u64>, so_ver: bool) {
        let linha = |ui: &mut Ui, l: f32, icone: Icone, nome: &str, fim: &str, cor: Color32| {
            let (r, resp) = ui.allocate_exact_size(vec2(l, 44.0), Sense::click());
            let p = ui.painter();
            p.rect_filled(r, 12, FUNDO);
            icones::desenhar(p, icones::area(pos2(r.min.x + 21.0, r.center().y), 21.0), icone, cor);
            let g = super::super::linhas::nome_cortado(p, nome, l - 52.0 - if fim.is_empty() { 0.0 } else { 26.0 }, TEXTO);
            p.galley(pos2(r.min.x + 40.0, r.center().y - g.size().y / 2.0), g, TEXTO);
            p.text(pos2(r.max.x - 12.0, r.center().y), Align2::RIGHT_CENTER, fim, FontId::proportional(13.5), TEXTO_FRACO);
            (resp.clicked(), r.center())
        };
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        if let Some(p) = aberta.and_then(|id| self.projeto.pastas.iter().find(|p| p.id == id)).cloned() {
            ui.horizontal(|ui| {
                let resto = if so_ver { 0.0 } else { 188.0 };
                let (clicou, c) = linha(ui, largura - resto, Icone::Voltar, &p.nome, "", TEXTO);
                self.linhas.lugares.botoes.insert("sair da pasta", c);
                if clicou {
                    self.simbolos.biblioteca.abrir_pasta(None);
                }
                if so_ver {
                    return;
                }
                for (nome, cor, lugar) in [("Renomear", TEXTO, "renomear pasta"), ("Apagar", VERMELHO, "apagar pasta")] {
                    let r = ui.add(egui::Button::new(egui::RichText::new(crate::idioma::tr(&nome)).size(13.5).color(cor)).min_size(vec2(88.0, 44.0)).corner_radius(12).fill(PAINEL_CLARO));
                    self.linhas.lugares.botoes.insert(lugar, r.rect.center());
                    if r.clicked() && nome == "Renomear" {
                        self.simbolos.janela = Some(Janela::Nome(Nomear::RenomearPasta(p.id), p.nome.clone(), true));
                    } else if r.clicked() {
                        self.simbolos.biblioteca.apagar_pasta = Some(p.id);
                    }
                }
            });
            return;
        }
        let pastas: Vec<_> = self.projeto.pastas.iter().map(|p| (p.id, p.nome.clone(), self.projeto.simbolos.iter().filter(|s| s.pasta == Some(p.id)).count())).collect();
        let l = (largura - 6.0) / 2.0;
        egui::ScrollArea::vertical().id_salt("pastas").max_height(150.0).auto_shrink([false, true]).show(ui, |ui| {
            for (k, par) in pastas.chunks(2).enumerate() {
                ui.horizontal(|ui| {
                    for (j, (id, nome, n)) in par.iter().enumerate() {
                        let (clicou, c) = linha(ui, l, Icone::Pasta, nome, &n.to_string(), DESTAQUE);
                        if k == 0 {
                            self.linhas.lugares.botoes.insert(["pasta 1", "pasta 2"][j], c);
                        }
                        if clicou {
                            self.simbolos.biblioteca.abrir_pasta(Some(*id));
                        }
                    }
                });
            }
        });
        if so_ver {
            return;
        }
        ui.horizontal(|ui| {
            for (nome, l) in [("+ Nova pasta", largura * 0.36), (t!("Trazer de outro projeto"), largura * 0.64 - 6.0)] {
                let r = ui.add(egui::Button::new(egui::RichText::new(crate::idioma::tr(&nome)).size(14.0)).min_size(vec2(l, 40.0)).corner_radius(12).fill(PAINEL_CLARO));
                self.linhas.lugares.botoes.insert(nome, r.rect.center());
                if r.clicked() && nome == "+ Nova pasta" {
                    self.simbolos.janela = Some(Janela::Nome(Nomear::NovaPasta(None), String::new(), true));
                } else if r.clicked() {
                    let ctx = ui.ctx().clone();
                    self.abrir_trazer(&ctx, None);
                }
            }
        });
    }

    /// Para que pasta vai o symbol, e o que acontece ao apagar uma pasta.
    pub(in super::super) fn perguntas_das_pastas(&mut self, ctx: &egui::Context) {
        if let Some(id) = self.simbolos.biblioteca.apagar_pasta {
            let nome = self.projeto.pastas.iter().find(|p| p.id == id).map(|p| p.nome.clone()).unwrap_or_default();
            let mut apagou = false;
            let fechar = folha(ctx, "apagar_pasta", false, |ui, largura| {
                let (_, x) = cabecalho(ui, largura, &tf!("Apagar a pasta {nome}?", nome = nome), false);
                ui.label(egui::RichText::new(t!("Os symbols dela não são apagados: voltam para fora da pasta.")).color(TEXTO_FRACO));
                let r = largo(ui, botao_largo(t!("Apagar a pasta"), largura));
                self.linhas.lugares.botoes.insert("apagar a pasta", r.rect.center());
                apagou = r.clicked();
                x
            });
            if apagou {
                self.historico.tudo(&mut self.projeto, |p| p.apagar_pasta(id));
                self.mudou_estrutura(self.agora);
                self.simbolos.biblioteca.abrir_pasta(None);
            }
            if apagou || fechar {
                self.simbolos.biblioteca.apagar_pasta = None;
            }
        }
        let Some(id) = self.simbolos.biblioteca.mover else { return };
        let varios: Vec<u64> = if self.simbolos.biblioteca.varios { self.simbolos.biblioteca.marca.clone().unwrap_or_default() } else { vec![id] };
        let Some((nome, atual)) = self.projeto.simbolo(id).map(|s| (if varios.len() > 1 { tf!("{} symbols", varios.len()) } else { s.nome.clone() }, s.pasta)) else {
            self.simbolos.biblioteca.mover = None;
            return;
        };
        let opcoes: Vec<(Option<u64>, String)> = std::iter::once((None, t!("Fora das pastas").to_owned())).chain(self.projeto.pastas.iter().map(|p| (Some(p.id), p.nome.clone()))).collect();
        let (mut tocou, mut nova) = (None, false);
        let fechar = folha(ctx, "mover_symbol", false, |ui, largura| {
            let (_, x) = cabecalho(ui, largura, &tf!("Mover {nome} para", nome = nome), false);
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height() * 0.4).max(160.0)).auto_shrink([false, true]).show(ui, |ui| {
                for (n, (p, nome)) in opcoes.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(largura, 46.0), Sense::click());
                    let este = *p == atual;
                    ui.painter().rect_filled(r, 12, if este { DESTAQUE.gamma_multiply(0.28) } else { PAINEL_CLARO.gamma_multiply(0.6) });
                    icones::desenhar(ui.painter(), icones::area(pos2(r.min.x + 22.0, r.center().y), 21.0), if p.is_some() { Icone::Pasta } else { Icone::Biblioteca }, if p.is_some() { DESTAQUE } else { TEXTO });
                    ui.painter().text(pos2(r.min.x + 42.0, r.center().y), Align2::LEFT_CENTER, nome, FontId::proportional(16.0), TEXTO);
                    if n < 4 {
                        self.linhas.lugares.botoes.insert(["mover 0", "mover 1", "mover 2", "mover 3"][n], r.center());
                    }
                    if resp.clicked() {
                        tocou = Some(*p);
                    }
                }
            });
            let r = largo(ui, egui::Button::new(egui::RichText::new(t!("+ Nova pasta")).size(16.0)).fill(PAINEL_CLARO).corner_radius(14).min_size(vec2(largura, 46.0)));
            nova = r.clicked();
            x
        });
        if let Some(p) = tocou {
            if p != atual || varios.len() > 1 {
                self.historico.tudo(&mut self.projeto, |x| varios.iter().for_each(|&id| x.mover_para_pasta(id, p)));
                self.mudou_estrutura(self.agora);
            }
            if varios.len() > 1 {
                self.simbolos.biblioteca.abrir_pasta(p);
                self.simbolos.biblioteca.marca = None;
            } else {
                self.simbolos.biblioteca.mostrar(id, p);
            }
        }
        if nova {
            self.simbolos.janela = Some(Janela::Nome(Nomear::NovaPasta(Some(id)), String::new(), true));
        }
        if tocou.is_some() || nova || fechar {
            (self.simbolos.biblioteca.mover, self.simbolos.biblioteca.varios) = (None, false);
        }
    }

    fn trocar_por(&mut self, novo: u64) {
        if self.tween_escolhida() {
            return self.trocar_o_do_tween(novo);
        }
        if let Err(e) = self.pode_colocar(novo) {
            self.aviso_pendente = Some(e);
            return;
        }
        let centro = self.projeto.centro_do_simbolo(novo);
        self.mudar_simbolo(|i| {
            // o pivô vai para o centro do novo, no mesmo lugar do canvas
            (i.simbolo, i.c) = (novo, centro);
            if i.formato.is_some() {
                i.formato = None;
            }
        });
        self.firmar_simbolo();
        self.recompor = true;
        self.usou_simbolo(novo);
    }

    /// A camada inteira passa para o symbol novo, com o mesmo movimento.
    fn trocar_o_do_tween(&mut self, novo: u64) {
        let (c, f) = (self.camada, self.instante());
        if let Err(e) = self.pode_entrar(novo) {
            self.aviso_pendente = Some(e);
            return;
        }
        if self.camada_bloqueada(c) {
            return;
        }
        let centro = self.projeto.centro_do_simbolo(novo);
        self.estrutura(self.agora, |p| {
            let nome = |p: &clipbook_nucleo::Projeto, id| p.simbolo(id).map(|s| s.nome.clone());
            let t = p.camadas[c].tween.as_ref().unwrap();
            let k = t.antes_de(f).unwrap_or(0);
            let (velho, trecho) = (t.chaves[k].i.simbolo, t.trecho(k));
            // o nome da camada só muda se ainda era o do symbol
            if let (true, Some(n)) = (nome(p, velho).as_ref() == Some(&p.camadas[c].nome), nome(p, novo)) {
                p.camadas[c].nome = n;
            }
            // só o trecho deste instante: cada trecho tem o seu symbol
            for k in &mut p.camadas[c].tween.as_mut().unwrap().chaves[trecho] {
                (k.i.simbolo, k.i.c, k.i.formato) = (novo, centro, None);
            }
        });
        self.usou_simbolo(novo);
    }

    /// Pergunta o que fazer com os frames que usam o symbol.
    pub(in super::super) fn pergunta_de_apagar(&mut self, ctx: &egui::Context) {
        let Some(id) = self.simbolos.biblioteca.apagar else { return };
        let varios: Vec<u64> = if self.simbolos.biblioteca.varios { self.simbolos.biblioteca.marca.clone().unwrap_or_default() } else { vec![id] };
        let Some(nome) = self.projeto.simbolo(id).map(|s| if varios.len() > 1 { tf!("{} symbols", varios.len()) } else { s.nome.clone() }) else {
            self.simbolos.biblioteca.apagar = None;
            return;
        };
        let usos = self.projeto.usos_dos_simbolos();
        let n: usize = varios.iter().map(|i| usos.get(i).copied().unwrap_or(0)).sum();
        let mut resposta = None;
        let fechar = folha(ctx, "simbolo_apagar", false, |ui, largura| {
            let (_, x) = cabecalho(ui, largura, &tf!("Apagar {nome}?", nome = nome), false);
            let frase = match n {
                0 => t!("Ele não está em nenhum frame.").into(),
                1 => t!("Ele aparece em 1 frame. O que fazer com ele?").into(),
                _ => tf!("Ele aparece em {n} frames. O que fazer com eles?", n = n),
            };
            ui.label(egui::RichText::new(crate::idioma::tr(&frase)).color(TEXTO_FRACO));
            let simples = |t: &str, cor: Color32| egui::Button::new(egui::RichText::new(t.to_owned()).size(16.0).color(cor)).fill(PAINEL_CLARO).corner_radius(14).min_size(vec2(largura, 48.0));
            if n > 0 {
                let r = largo(ui, botao_largo(t!("Separar em desenho nos frames"), largura));
                self.linhas.lugares.botoes.insert("virar nos frames", r.rect.center());
                if r.clicked() {
                    resposta = Some(true);
                }
                if largo(ui, simples(t!("Apagar dos frames também"), VERMELHO)).clicked() {
                    resposta = Some(false);
                }
            } else if largo(ui, botao_largo(t!("Apagar"), largura)).clicked() {
                resposta = Some(false);
            }
            x | largo(ui, simples(t!("Voltar"), TEXTO)).clicked()
        });
        if let Some(virar) = resposta {
            self.apagar_varios_da_biblioteca(&varios, virar);
            self.simbolos.biblioteca.marca = None;
        }
        if resposta.is_some() || fechar {
            (self.simbolos.biblioteca.apagar, self.simbolos.biblioteca.varios) = (None, false);
        }
    }

    /// Roteiro de teste: escolhe o primeiro symbol.
    pub fn biblioteca_teste(&mut self) {
        self.simbolos.biblioteca.escolhido = self.projeto.simbolos.first().map(|s| s.id);
    }

    /// Nome ou pergunta de apagar na tela: a folha da Biblioteca espera.
    pub(in super::super) fn pergunta_de_simbolo_aberta(&self) -> bool {
        let b = &self.simbolos.biblioteca;
        self.simbolos.janela.is_some() || self.simbolos.trazer.is_some() || b.apagar.is_some() || b.mover.is_some() || b.apagar_pasta.is_some()
    }

    /// Um passo só do desfazer, para todos.
    pub(in super::super) fn apagar_varios_da_biblioteca(&mut self, ids: &[u64], virar: bool) {
        let cache = &self.simbolos.cache;
        self.historico.tudo(&mut self.projeto, |p| {
            if virar {
                clipbook_render::virar_desenho(p, cache, &|_, _, _, _, i| ids.contains(&i.simbolo));
            }
            ids.iter().for_each(|&id| p.apagar_simbolo(id));
        });
        self.simbolos.limpar();
        self.mudou_estrutura(self.agora);
    }
}

/// "Robô 2" → "Robô", para a cópia virar "Robô 3".
fn nome_base(nome: &str) -> String {
    let b = nome.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    if b.is_empty() { nome.into() } else { b.into() }
}
