//! Roteiro de teste visual (só para desenvolvimento).
//!
//! Com `CLIPBOOK_ROTEIRO=<pasta>`, o app executa sozinho, com eventos de
//! ponteiro simulados: desenha um traço, contorna com o laço, move a seleção,
//! escreve um texto, tira capturas de tela em `<pasta>` e fecha.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, pos2, vec2, ColorImage, Event, Modifiers, PointerButton, Pos2};

use crate::{ClipBookApp, Ferramenta};

enum Passo {
    Evento(Event),
    Captura(&'static str),
    Codigo(fn(&mut ClipBookApp, &egui::Context)),
    /// Toca (1 ponto) ou arrasta (vários) em lugares calculados na hora.
    Toque(&'static str, fn(&crate::editor::Lugares) -> Vec<Pos2>),
    Segurar(fn(&crate::editor::Lugares) -> Pos2),
}

pub struct Roteiro {
    pasta: PathBuf,
    quadro: u32,
    passos: BTreeMap<u32, Vec<Passo>>,
    eventos: Vec<Event>,
    montado: bool,
}

fn apertar(p: Pos2, apertado: bool) -> Event {
    Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: apertado, modifiers: Modifiers::NONE }
}

impl Roteiro {
    pub fn do_ambiente() -> Option<Self> {
        let pasta = PathBuf::from(std::env::var_os("CLIPBOOK_ROTEIRO")?);
        let _ = std::fs::create_dir_all(&pasta);
        Some(Self { pasta, quadro: 0, passos: BTreeMap::new(), eventos: Vec::new(), montado: false })
    }

    pub fn injetar(&mut self, raw: &mut egui::RawInput) {
        // Ignora o mouse de verdade (se passar sobre a janela durante o teste).
        raw.events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone | Event::MouseMoved(_)));
        for e in self.eventos.drain(..) {
            // o mesmo que a tela do celular manda: com toque, segurar parado tem regras próprias
            if let Event::PointerButton { pos, pressed, .. } = &e {
                let phase = if *pressed { egui::TouchPhase::Start } else { egui::TouchPhase::End };
                raw.events.push(Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase, pos: *pos, force: None });
            }
            raw.events.push(e);
        }
    }

    fn em(&mut self, q: u32, p: Passo) {
        self.passos.entry(q).or_default().push(p);
    }

    /// Arrasto com o dedo: aperta em `pts[0]`, passa por todos e solta. Devolve o quadro seguinte.
    fn arrastar(&mut self, mut q: u32, pts: &[Pos2]) -> u32 {
        self.em(q, Passo::Evento(Event::PointerMoved(pts[0])));
        q += 1;
        self.em(q, Passo::Evento(apertar(pts[0], true)));
        for p in pts {
            q += 1;
            self.em(q, Passo::Evento(Event::PointerMoved(*p)));
        }
        q += 1;
        self.em(q, Passo::Evento(apertar(*pts.last().unwrap(), false)));
        q + 3
    }

    /// Só a barrinha rápida: sai e volta, com uma captura a cada 3 quadros.
    fn montar_barra(&mut self) {
        let mut q = 30;
        self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().mostrar_barra_teste(false)));
        for nome in ["sai1", "sai2", "sai3", "sai4", "sai5", "sai6", "sai7", "sai8"] {
            q += 3;
            self.em(q, Passo::Captura(nome));
        }
        q += 20;
        self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().mostrar_barra_teste(true)));
        for nome in ["vem1", "vem2", "vem3", "vem4", "vem5", "vem6", "vem7", "vem8"] {
            q += 3;
            self.em(q, Passo::Captura(nome));
        }
        self.em(q + 10, Passo::Codigo(|_, ctx| ctx.send_viewport_cmd(egui::ViewportCommand::Close)));
    }

    fn montar(&mut self, centro: Pos2) {
        let arco: Vec<Pos2> = (0..24)
            .map(|i| {
                let t = i as f32 / 23.0;
                pos2(centro.x - 100.0 + 200.0 * t, centro.y + 10.0 - 60.0 * (t * std::f32::consts::PI).sin())
            })
            .collect();
        let mut q = 5;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.ir_para(50);
            }
        }));
        q = self.arrastar(q + 5, &arco);
        q += 8;
        self.em(q, Passo::Captura("1_editor"));
        q += 4;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.abrir_painel_pincel();
            }
        }));
        q += 6;
        self.em(q, Passo::Captura("2_opcoes_pincel"));
        q += 3;
        // Laço em volta do arco
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.usar_ferramenta(Ferramenta::Laco);
            }
        }));
        q += 3;
        let cantos = [vec2(-125.0, -80.0), vec2(125.0, -80.0), vec2(125.0, 30.0), vec2(-125.0, 30.0), vec2(-125.0, -78.0)];
        let mut laco = Vec::new();
        for w in cantos.windows(2) {
            for k in 0..8 {
                laco.push(centro + w[0] + (w[1] - w[0]) * (k as f32 / 8.0));
            }
        }
        q = self.arrastar(q, &laco);
        q += 4;
        self.em(q, Passo::Captura("3_laco_selecionado"));
        q += 2;
        // Arrasta a seleção para baixo e para a direita
        let mover: Vec<Pos2> = (0..12).map(|i| centro + vec2(0.0, -20.0) + vec2(70.0, 90.0) * (i as f32 / 11.0)).collect();
        q = self.arrastar(q, &mover);
        q += 4;
        self.em(q, Passo::Captura("4_laco_movido"));
        q += 2;
        for (modo, nome) in [(1u8, "4b_perspectiva"), (2, "4c_deformar"), (0, "")] {
            let f: fn(&mut ClipBookApp, &egui::Context) = match modo {
                1 => |app, _| app.editor.as_mut().unwrap().deformar_teste(1),
                2 => |app, _| app.editor.as_mut().unwrap().deformar_teste(2),
                _ => |app, _| app.editor.as_mut().unwrap().deformar_teste(0),
            };
            self.em(q, Passo::Codigo(f));
            q += 6;
            if !nome.is_empty() {
                self.em(q, Passo::Captura(nome));
                q += 2;
            }
        }
        // Texto
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.usar_ferramenta(Ferramenta::Texto);
                ed.escrever_texto("Olá, ClipBook!", [640.0, 110.0]);
            }
        }));
        q += 8;
        self.em(q, Passo::Captura("5_texto"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.usar_ferramenta(Ferramenta::Pincel); // confirma o texto
            }
        }));
        q += 6;
        self.em(q, Passo::Captura("6_confirmado"));
        q += 2;
        // Desfazer duas vezes: some o texto, o arco volta ao lugar
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.desfazer_agora();
                ed.desfazer_agora();
            }
        }));
        q += 6;
        self.em(q, Passo::Captura("6b_desfeito"));
        q += 2;
        // Modos de camada: camada nova por cima, traço laranja, Multiplicar, depois desfazer o modo.
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.nova_camada_teste();
            }
        }));
        q += 4;
        let faixa: Vec<Pos2> = (0..16).map(|i| centro + vec2(-110.0 + 290.0 * (i as f32 / 15.0), -40.0 + 20.0 * (i as f32 / 15.0))).collect();
        q = self.arrastar(q, &faixa);
        q += 4;
        self.em(q, Passo::Captura("14_camada_normal"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.definir_modo_teste(clipbook_nucleo::ModoMistura::Multiplicar);
            }
        }));
        q += 6;
        self.em(q, Passo::Captura("15_camada_multiplicar"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.abrir_painel_camadas(true);
            }
        }));
        q += 6;
        self.em(q, Passo::Captura("16_painel_camadas"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.abrir_opcoes_camada_teste();
            }
        }));
        q += 6;
        self.em(q, Passo::Captura("16b_opcoes_camada"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.abrir_painel_camadas(false);
            }
        }));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.desfazer_agora();
                eprintln!("modo depois de desfazer: {:?}", ed.modo_atual());
                ed.refazer_agora();
                eprintln!("modo depois de refazer: {:?}", ed.modo_atual());
            }
        }));
        q += 6;
        // Seletor de cor (aberto pela bolinha da barra rápida)
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.abrir_seletor_cor_teste(true);
            }
        }));
        q += 6;
        self.em(q, Passo::Captura("17_seletor_cor"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.abrir_seletor_cor_teste(false);
            }
        }));
        q += 4;
        // Menu ⋮: lista, grade, todos os frames
        for (pagina, nome) in [(Some("lista"), "18_menu"), (Some("grade"), "19_menu_grade"), (Some("frames"), "20_menu_frames"), (None, "")] {
            let f: fn(&mut ClipBookApp, &egui::Context) = match pagina {
                Some("lista") => |app, _| app.editor.as_mut().unwrap().abrir_menu_teste(Some("lista")),
                Some("grade") => |app, _| app.editor.as_mut().unwrap().abrir_menu_teste(Some("grade")),
                Some(_) => |app, _| app.editor.as_mut().unwrap().abrir_menu_teste(Some("frames")),
                None => |app, _| app.editor.as_mut().unwrap().abrir_menu_teste(None),
            };
            self.em(q, Passo::Codigo(f));
            q += 6;
            if !nome.is_empty() {
                self.em(q, Passo::Captura(nome));
                q += 2;
            }
        }
        // Imagem: um PNG gerado vira seleção
        self.em(q, Passo::Codigo(|app, _| {
            let mut d = clipbook_nucleo::Desenho::vazio(300, 200);
            for y in 0..200 {
                for x in 0..300 {
                    d.por(x, y, [(x * 255 / 300) as u8, 80, (y * 255 / 200) as u8, 255]);
                }
            }
            let png = clipbook_arquivo::png_codificar(&d).unwrap();
            let msg = app.editor.as_mut().unwrap().adicionar_imagem(&png);
            eprintln!("imagem: {msg}");
        }));
        q += 6;
        self.em(q, Passo::Captura("21_imagem_adicionada"));
        q += 2;
        // Vista girada 30° com a grade: desenho, laço e alças continuam no lugar certo
        self.em(q, Passo::Codigo(|app, _| {
            let ed = app.editor.as_mut().unwrap();
            ed.usar_ferramenta(Ferramenta::Pincel);
            ed.girar_teste(30.0);
            ed.abrir_menu_teste(Some("grade"));
        }));
        q += 4;
        self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().abrir_menu_teste(None)));
        q += 4;
        let traco: Vec<Pos2> = (0..16).map(|i| pos2(150.0 + i as f32 * 12.0, 300.0 + (i as f32 * 0.6).sin() * 30.0)).collect();
        q = self.arrastar(q + 2, &traco);
        q += 4;
        self.em(q, Passo::Captura("22_girado"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            let ed = app.editor.as_mut().unwrap();
            ed.ajustar_a_tela();
            ed.desfazer_agora();
        }));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            let ed = app.editor.as_mut().unwrap();
            ed.desfazer_agora();
            ed.abrir_menu_teste(None);
        }));
        q += 4;
        // Áudio: painel, um som gerado (seno de 1 s) e play por ~1,5 s
        self.em(q, Passo::Codigo(|app, ctx| {
            if let Some(ed) = &mut app.editor {
                ed.ir_para(0);
                let msg = ed.adicionar_audio("bip_teste.wav", wav_seno(22050, 1.0));
                eprintln!("áudio: {msg}");
                ed.abrir_painel_audio();
            }
            let _ = ctx;
        }));
        q += 30;
        self.em(q, Passo::Captura("8_painel_audio"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.ir_para(5);
                let msg = ed.adicionar_audio("segundo_som.wav", wav_seno(22050, 2.0));
                eprintln!("áudio 2: {msg}");
                ed.ir_para(0);
            }
        }));
        q += 30;
        self.em(q, Passo::Captura("8b_duas_pistas"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                ed.alternar_play();
                eprintln!("antes do play: {}", ed.info_audio());
            }
        }));
        q += 90;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ed) = &mut app.editor {
                eprintln!("tocando: {}", ed.info_audio());
                ed.alternar_play();
            }
        }));
        q += 4;
        self.em(q, Passo::Captura("9_depois_do_play"));
        q += 2;
        // Tira de frames com a onda: fecha o editor de áudio e arrasta a tira (folhear)
        self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().fechar_painel_audio()));
        q += 4;
        self.em(q, Passo::Captura("9b_tira_com_onda"));
        q += 2;
        let y = 880.0 - 70.0;
        let folhear: Vec<Pos2> = (0..14).map(|i| pos2(330.0 - i as f32 * 14.0, y)).collect();
        q = self.arrastar(q, &folhear);
        q += 40;
        self.em(q, Passo::Captura("9c_tira_folheada"));
        q += 2;
        // Exportar: tela de escolha, MP4 com som, resultado
        self.em(q, Passo::Codigo(|app, _| app.exportacao = Some(Default::default())));
        q += 6;
        self.em(q, Passo::Captura("10_exportar"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| {
            if let Some(ex) = &mut app.exportacao {
                ex.iniciar_automatico(crate::exportar::Formato::Mp4);
            }
        }));
        q += 3;
        self.em(q, Passo::Captura("11_exportando"));
        q += 150;
        self.em(q, Passo::Captura("12_exportado"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| app.exportacao = None));
        q += 2;
        self.em(q, Passo::Codigo(|app, ctx| app.fechar_editor(ctx)));
        q += 15;
        self.em(q, Passo::Captura("7_galeria"));
        q += 2;
        self.em(q, Passo::Codigo(|app, _| app.galeria.aba_filmes = true));
        q += 5;
        self.em(q, Passo::Captura("13_filmes"));
        q += 10;
        self.em(q, Passo::Codigo(|_, ctx| ctx.send_viewport_cmd(egui::ViewportCommand::Close)));
    }

    fn tocar(&mut self, q: u32, p: Pos2) -> u32 {
        self.em(q, Passo::Evento(Event::PointerMoved(p)));
        self.em(q + 1, Passo::Evento(apertar(p, true)));
        self.em(q + 3, Passo::Evento(apertar(p, false)));
        q + 6
    }

    /// Animador Avançado (abrir com `Tedt.fc` ou parecido: 3 camadas de 6 frames).
    /// Toca de verdade na tela: puxador, seleção, loop, borda, dividir, menu e áudio.
    fn montar_avancado(&mut self) {
        fn ver(app: &mut ClipBookApp, _: &egui::Context) {
            eprintln!("{}", app.editor.as_ref().unwrap().ver_camada_teste());
        }
        let mut q = 5;
        self.em(q, Passo::Codigo(|app, ctx| {
            app.config.layout = crate::configuracoes::Layout::Avancado;
            app.aviso = None;
            let _ = ctx;
            let ed = app.editor.as_mut().unwrap();
            ed.ir_para(0);
            ed.escolher_camada_teste(1);
        }));
        q += 12;
        self.em(q, Passo::Captura("a1_fechada"));
        // puxador para cima
        self.em(q + 2, Passo::Toque("puxador", |l| (0..10).map(|i| l.puxador - vec2(0.0, i as f32 * 12.0)).collect()));
        q += 24;
        q += 40;
        self.em(q, Passo::Captura("a2_aberta"));
        self.em(q + 1, Passo::Codigo(|app, _| eprintln!("puxador: {:?}", app.editor.as_ref().unwrap().lugares_teste())));
        q += 4;
        // daqui em diante os lugares saem da própria tela
        let passos: [(&'static str, fn(&crate::editor::Lugares) -> Vec<Pos2>, &'static str); 9] = [
            ("selecionar", |l| vec![l.selecionar], ""),
            ("marcar 1-3", |l| vec![l.frame(1, 0), l.frame(1, 1), l.frame(1, 2)], "a3_marcados"),
            ("adicionar loop", |l| vec![l.adicionar_loop], "a4_loop"),
            ("puxar a borda", |l| (0..12).map(|i| l.borda_direita + vec2(i as f32 * 10.0, 0.0)).collect(), "a5_esticado"),
            ("ir ao frame 2 do loop", |l| vec![l.frame(1, 1)], ""),
            ("dividir", |l| vec![l.dividir], "a6_dividido"),
            ("desagrupar", |l| vec![l.desagrupar], "a7_desagrupado"),
            ("cabeca da camada de baixo", |l| vec![l.cabeca(0)], ""),
            ("folhear", |l| (0..10).map(|i| l.frame(0, 2) - vec2(i as f32 * 9.0, 0.0)).collect(), "a8_folheado"),
        ];
        for (nome, lugar, foto) in passos {
            self.em(q, Passo::Toque(nome, lugar));
            q += 44;
            self.em(q, Passo::Codigo(ver));
            if !foto.is_empty() {
                self.em(q, Passo::Captura(foto));
            }
            q += 3;
        }
        // menu do frame: segurar 0,6 s
        self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().ir_para(1)));
        q += 30;
        self.em(q, Passo::Segurar(|l| l.frame(2, 1)));
        q += 70;
        self.em(q, Passo::Captura("a9_menu"));
        q += 3;
        self.em(q, Passo::Codigo(|app, _| {
            let ed = app.editor.as_mut().unwrap();
            eprintln!("áudio: {}", ed.adicionar_audio("voz.wav", wav_seno(22050, 0.4)));
            ed.ir_para(2);
        }));
        q += 60;
        self.em(q, Passo::Captura("b1_audio"));
        q += 3;
        self.em(q, Passo::Codigo(|app, _| {
            let ed = app.editor.as_mut().unwrap();
            for _ in 0..20 {
                ed.desfazer_agora();
            }
        }));
        q += 30;
        self.em(q, Passo::Codigo(ver));
        self.em(q, Passo::Captura("b2_desfeito"));
        q += 3;
        self.em(q, Passo::Codigo(|app, ctx| {
            app.fechar_editor(ctx);
            app.tela_config = true;
        }));
        q += 8;
        self.em(q, Passo::Captura("b3_configuracoes"));
        q += 10;
        self.em(q, Passo::Codigo(|_, ctx| ctx.send_viewport_cmd(egui::ViewportCommand::Close)));
    }

    /// `CLIPBOOK_ROTEIRO_AVANCADO=inbetween`: o caminho inteiro do Inbetween e os áudios.
    fn montar_inbetween(&mut self) {
        fn ver(app: &mut ClipBookApp, _: &egui::Context) {
            let ed = app.editor.as_ref().unwrap();
            let sons: Vec<String> = ed.projeto.audios.iter().map(|f| format!("{}@{}:{:.2}-{:.2}+{:.2}", f.nome, f.pista, f.inicio, f.fim(), f.corte)).collect();
            let desl: Vec<i32> = ed.projeto.camadas[0].celulas.iter().map(|c| c.desloc[0]).collect();
            eprintln!("  {} | {desl:?} | {sons:?}", ed.inbetween_teste());
        }
        let mut q = 5;
        self.em(q, Passo::Codigo(|app, _| {
            app.config.layout = crate::configuracoes::Layout::Avancado;
            app.aviso = None;
            let ed = app.editor.as_mut().unwrap();
            let p = &mut ed.projeto;
            let (w, h) = (p.largura as f32, p.altura as f32);
            let mut bola = |cx: f32, cy: f32| {
                let mut d = clipbook_nucleo::Desenho::vazio(p.largura, p.altura);
                for y in 0..p.altura {
                    for x in 0..p.largura {
                        let r = ((x as f32 - cx * w) / (w * 0.1)).hypot((y as f32 - cy * h) / (w * 0.08));
                        if (0.85..1.0).contains(&r) {
                            d.por(x as i32, y as i32, [20, 20, 20, 255]);
                        }
                    }
                }
                p.adicionar_desenho(d)
            };
            let (a, b) = (bola(0.22, 0.75), bola(0.78, 0.25));
            use clipbook_nucleo::Celula;
            p.camadas[0].celulas = vec![Celula::com(a, 1), Celula::vazia(1), Celula::com(b, 1), Celula::vazia(3)];
            p.camadas.truncate(1);
            ed.escolher_camada_teste(0);
            ed.ir_para(0);
        }));
        q += 12;
        self.em(q, Passo::Toque("puxador", |l| (0..10).map(|i| l.puxador - vec2(0.0, i as f32 * 12.0)).collect()));
        q += 64;
        type Lugar = fn(&crate::editor::Lugares) -> Vec<Pos2>;
        fn linha(a: Pos2, b: Pos2) -> Vec<Pos2> {
            (0..10).map(|i| a + (b - a) * (i as f32 / 9.0)).collect()
        }
        let passos: [(&'static str, Lugar, &'static str); 21] = [
            ("inbetween", |l| vec![l.inbetween], "i1_escolher"),
            ("frame vazio", |l| vec![l.frame(0, 1)], ""),
            ("frame B", |l| vec![l.frame(0, 2)], "i2_reta"),
            ("tocar na linha", |l| vec![l.pontos[0] + (l.pontos[1] - l.pontos[0]) * 0.5], "i3_balao"),
            ("adicionar ponto", |l| vec![l.balao.center()], ""),
            ("arrastar ponto", |l| linha(l.pontos[1], l.pontos[1] + vec2(-70.0, -60.0)), "i4_ponto"),
            ("arrastar alça", |l| linha(l.alcas[0], l.alcas[0] + vec2(-10.0, 30.0)), "i5_alca"),
            ("tocar no ponto", |l| vec![l.pontos[1]], "i6_balao_ponto"),
            ("adicionar frames", |l| vec![l.canto.right_center() - vec2(40.0, 0.0)], "i7_adicionar"),
            ("mais um", |l| vec![l.canto.right_center() - vec2(24.0, 0.0)], ""),
            ("velocidade", |l| vec![l.velocidade], "i8_velocidade"),
            ("suave", |l| vec![l.cartao.center() + vec2(80.0, 33.0)], "i9_suave"),
            ("gráfico", |l| linha(l.cartao.left_top() + vec2(72.0, 208.0), l.cartao.left_top() + vec2(110.0, 130.0)), "j1_sua"),
            ("ok", |l| vec![l.ok], ""),
            ("prévia", |l| vec![l.pronto - vec2(94.0, 0.0)], "j2_previa"),
            ("parar", |l| vec![l.pronto - vec2(94.0, 0.0)], ""),
            ("pronto", |l| vec![l.pronto], "j3_pronto"),
            ("frame criado", |l| vec![l.frame(0, 2)], ""),
            ("inbetween de novo", |l| vec![l.inbetween], "j4_pergunta"),
            ("editar", |l| vec![l.balao.left_center() + vec2(50.0, 0.0)], "j5_editar"),
            ("cancelar", |l| vec![pos2(50.0, l.pronto.y)], "j6_cancelado"),
        ];
        for (nome, lugar, foto) in passos {
            self.em(q, Passo::Toque(nome, lugar));
            q += 40;
            self.em(q, Passo::Codigo(ver));
            if !foto.is_empty() {
                self.em(q, Passo::Captura(foto));
            }
            q += 3;
        }
        // áudio: dois na mesma pista, cortar o primeiro e arrastar um pedaço por cima do outro
        self.em(q, Passo::Codigo(|app, _| {
            let ed = app.editor.as_mut().unwrap();
            ed.ir_para(0);
            ed.pedir_pista_teste(0);
            eprintln!("{}", ed.adicionar_audio("um.wav", wav_seno(22050, 0.5)));
            ed.ir_para(2);
            ed.pedir_pista_teste(0);
            eprintln!("{}", ed.adicionar_audio("dois.wav", wav_seno(22050, 0.25)));
            ed.ir_para(3);
        }));
        q += 50;
        self.em(q, Passo::Codigo(ver));
        self.em(q, Passo::Captura("k1_dois_audios"));
        q += 4;
        let passos: [(&'static str, Lugar, &'static str); 5] = [
            ("soltar a escolha", |l| vec![l.frame(0, 3)], ""),
            ("escolher o um", |l| vec![l.audio(0, 1.5)], "k2_escolhido"),
            ("tesoura", |l| vec![l.dividir], "k3_dividido"),
            ("arrastar o pedaço", |l| linha(l.audio(0, 4.5), l.audio(0, 8.5)), "k4_por_cima"),
            ("escolher o primeiro", |l| vec![l.audio(0, 1.5)], ""),
        ];
        for (nome, lugar, foto) in passos {
            self.em(q, Passo::Toque(nome, lugar));
            q += 44;
            self.em(q, Passo::Codigo(ver));
            if !foto.is_empty() {
                self.em(q, Passo::Captura(foto));
            }
            q += 3;
        }
        self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().desfazer_agora()));
        q += 10;
        self.em(q, Passo::Codigo(ver));
        self.em(q, Passo::Captura("k5_desfeito"));
        q += 10;
        // folhear (toca trechinhos) e dar play: logo em seguida e depois de o som descansar
        for espera in [5, 200] {
            self.em(q, Passo::Toque("folhear", |l| linha(l.frame(0, 3), l.frame(0, 3) + vec2(120.0, 0.0))));
            q += 20 + espera;
            for depois in [0, 20, 20] {
                q += depois;
                if depois == 0 {
                    self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().alternar_play()));
                }
                self.em(q + 1, Passo::Codigo(|app, _| eprintln!("  play: {}", app.editor.as_ref().unwrap().info_audio())));
            }
            q += 4;
            self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().alternar_play()));
            q += 6;
        }
        self.em(q, Passo::Codigo(|_, ctx| ctx.send_viewport_cmd(egui::ViewportCommand::Close)));
    }

    /// `CLIPBOOK_ROTEIRO_AVANCADO=symbols`: criar, mexer, editar por dentro, Biblioteca e Inbetween.
    fn montar_symbols(&mut self) {
        fn ver(app: &mut ClipBookApp, _: &egui::Context) {
            let ed = app.editor.as_ref().unwrap();
            let giros: Vec<String> = ed.projeto.camadas.iter().flat_map(|c| &c.celulas).map(|c| c.simbolos.iter().map(|i| format!("{:.0}°", i.rot)).collect::<Vec<_>>().join("+")).collect();
            eprintln!("  {} | {} | {giros:?}", ed.ver_simbolos_teste(), ed.inbetween_teste());
        }
        type Lugar = fn(&crate::editor::Lugares) -> Vec<Pos2>;
        fn linha(a: Pos2, b: Pos2) -> Vec<Pos2> {
            (0..10).map(|i| a + (b - a) * (i as f32 / 9.0)).collect()
        }
        fn no(l: &crate::editor::Lugares, x: f32, y: f32) -> Pos2 {
            l.canvas.lerp_inside(vec2(x, y))
        }
        fn b(l: &crate::editor::Lugares, nome: &str) -> Vec<Pos2> {
            vec![*l.botoes.get(nome).unwrap_or_else(|| panic!("sem {nome}"))]
        }
        let mut q = 5;
        self.em(q, Passo::Codigo(|app, _| {
            app.config.layout = crate::configuracoes::Layout::Avancado;
            app.aviso = None;
            let ed = app.editor.as_mut().unwrap();
            let p = &mut ed.projeto;
            let (w, h) = (p.largura as f32, p.altura as f32);
            let mut d = clipbook_nucleo::Desenho::vazio(p.largura, p.altura);
            for y in 0..p.altura {
                for x in 0..p.largura {
                    let (u, v) = ((x as f32 - 0.28 * w) / w, (y as f32 - 0.6 * h) / w);
                    let corpo = u.abs() < 0.10 && v.abs() < 0.12;
                    let olho = (u.abs() - 0.045).abs() < 0.018 && (v + 0.05).abs() < 0.018;
                    let antena = u.abs() < 0.008 && (-0.18..-0.11).contains(&v);
                    let cor = if olho { [255, 255, 255, 255] } else if corpo { [230, 110, 50, 255] } else if antena { [40, 40, 40, 255] } else { continue };
                    d.por(x as i32, y as i32, cor);
                }
            }
            use clipbook_nucleo::Celula;
            let id = p.adicionar_desenho(d);
            p.camadas[0].celulas = vec![Celula::com(id, 1), Celula::vazia(6)];
            p.camadas.truncate(1);
            p.audios.clear();
            ed.escolher_camada_teste(0);
            ed.ir_para(0);
            ed.usar_ferramenta(Ferramenta::Laco);
        }));
        q += 12;
        let passos: &[(&'static str, Lugar, &'static str)] = &[
            ("abrir a timeline", |l| (0..10).map(|i| l.puxador - vec2(0.0, i as f32 * 12.0)).collect(), "s0_inicio"),
            ("laço", |l| [(0.12, 0.2), (0.45, 0.2), (0.45, 0.95), (0.12, 0.95), (0.12, 0.22)].windows(2).flat_map(|w| linha(no(l, w[0].0, w[0].1), no(l, w[1].0, w[1].1))).collect(), "s1_laco"),
            ("virar symbol", |l| b(l, "aba"), "s2_nome"),
            ("criar", |l| b(l, "criar"), "s3_symbol"),
            ("arrastar", |l| linha(l.botoes["pivô"] + vec2(0.0, 18.0), l.botoes["pivô"] + vec2(20.0, 10.0)), ""),
            ("forma", |l| b(l, "Forma"), ""),
            ("perspectiva", |l| b(l, "Perspectiva"), "s4_perspectiva"),
            ("canto", |l| linha(l.pontos[0], l.pontos[0] + vec2(18.0, 14.0)), "s5_canto"),
            ("perspectiva desfaz", |l| b(l, "Normal"), ""),
            ("deformar", |l| b(l, "Deformar"), ""),
            ("ponto da grade", |l| linha(l.pontos[5], l.pontos[5] + vec2(-16.0, 12.0)), "s6_deformar"),
            ("deformar desfaz", |l| b(l, "Normal"), ""),
            ("editar", |l| b(l, "Editar"), "s7_dentro"),
            ("ok de dentro", |l| b(l, "ok symbol"), "s8_fora"),
            ("mais", |l| b(l, "Mais"), "s9_mais"),
            ("copiar", |l| b(l, "Copiar"), ""),
            ("frame 4", |l| vec![l.frame(0, 2)], ""),
            ("abrir gaveta", |l| b(l, "aba"), "t1_gaveta"),
            ("colocar", |l| b(l, "gaveta 1"), "t2_colocado"),
            ("mover B", |l| linha(l.botoes["pivô"] + vec2(0.0, 18.0), l.botoes["pivô"] + vec2(70.0, -20.0)), ""),
            ("girar B", |l| linha(l.alcas[0], l.botoes["pivô"] + vec2(80.0, 0.0)), ""),
            ("aumentar B", |l| linha(l.alcas[1], l.alcas[1] + (l.alcas[1] - l.botoes["pivô"]) * 0.3), "t3_girado"),
            ("ok", |l| b(l, "OK"), ""),
            ("frame 1", |l| vec![l.frame(0, 0)], ""),
            ("inbetween", |l| vec![l.inbetween], ""),
            ("final", |l| vec![l.frame(0, 2)], ""),
            ("adicionar frames", |l| vec![l.canto.right_center() - vec2(40.0, 0.0)], "t4_caminho"),
            ("giro", |l| b(l, "giro"), "t5_giro"),
            ("ok do giro", |l| vec![l.ok], ""),
            ("pronto", |l| vec![l.pronto], "t6_pronto"),
        ];
        for &(nome, lugar, foto) in passos {
            self.em(q, Passo::Toque(nome, lugar));
            q += 46;
            self.em(q, Passo::Codigo(ver));
            if !foto.is_empty() {
                self.em(q, Passo::Captura(foto));
            }
            q += 3;
        }
        for (k, foto) in [(2, "u1_frame3"), (4, "u2_frame5")] {
            let _ = k;
            self.em(q, Passo::Codigo(if k == 2 { |app, _| app.editor.as_mut().unwrap().ir_para(2) } else { |app, _| app.editor.as_mut().unwrap().ir_para(4) }));
            q += 30;
            self.em(q, Passo::Captura(foto));
            q += 3;
        }
        self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().abrir_menu_teste(None)));
        self.em(q + 1, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().abrir_menu_teste(Some("lista"))));
        q += 10;
        self.em(q, Passo::Captura("v1_menu"));
        q += 3;
        self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().abrir_menu_teste(Some("biblioteca"))));
        q += 10;
        self.em(q, Passo::Captura("v2_biblioteca"));
        for (nome, lugar, foto) in [("apagar", (|l| b(l, "bib apagar")) as Lugar, "v3_apagar"), ("virar nos frames", |l| b(l, "virar nos frames"), "v4_virou")] {
            q += 4;
            self.em(q, Passo::Toque(nome, lugar));
            q += 40;
            self.em(q, Passo::Codigo(ver));
            self.em(q, Passo::Captura(foto));
        }
        self.em(q + 10, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().desfazer_agora()));
        self.em(q + 20, Passo::Codigo(ver));
        self.em(q + 30, Passo::Codigo(|_, ctx| ctx.send_viewport_cmd(egui::ViewportCommand::Close)));
    }

    /// `CLIPBOOK_ROTEIRO_AVANCADO=camera`: criar, mover, keyframes, velocidade, Visor, desenhar fora.
    fn montar_camera(&mut self) {
        type Lugar = fn(&crate::editor::Lugares) -> Vec<Pos2>;
        fn ver(app: &mut ClipBookApp, _: &egui::Context) {
            eprintln!("  {}", app.editor.as_ref().unwrap().ver_camera_teste());
        }
        fn reta(a: Pos2, d: egui::Vec2) -> Vec<Pos2> {
            (0..12).map(|i| a + d * (i as f32 / 11.0)).collect()
        }
        self.em(5, Passo::Codigo(|app, _| {
            app.config.layout = crate::configuracoes::Layout::Avancado;
            app.aviso = None;
            let ed = app.editor.as_mut().unwrap();
            ed.usar_ferramenta(Ferramenta::Laco); // sem a gaveta do pincel por cima da timeline
            ed.ir_para(0);
            ed.escolher_camada_teste(0);
        }));
        self.em(60, Passo::Toque("abrir a timeline", |l| reta(l.puxador, vec2(0.0, -230.0))));
        self.em(125, Passo::Captura("a0_aberta"));
        let mut q = 140;
        let passos: [(&'static str, Lugar, &'static str); 32] = [
            ("nova camada", |l| vec![l.botoes["nova camada"]], "a1_mais"),
            ("câmera", |l| vec![l.botoes["Câmera"]], "a2_criada"),
            ("puxar canto", |l| reta(l.botoes["camera canto"], vec2(-50.0, -28.0)), "a3_zoom"),
            ("puxar corpo", |l| reta(l.botoes["camera centro"], vec2(-40.0, 20.0)), ""),
            ("ir ao 3 na linha da câmera", |l| vec![l.chave(2)], ""),
            ("arrastar em outro frame", |l| reta(l.botoes["camera centro"], vec2(90.0, -50.0)), "a4_auto_keyframe"),
            ("girar", |l| reta(l.botoes["camera giro"], vec2(45.0, 12.0)), "a5_giro"),
            ("voltar ao keyframe 1", |l| vec![l.chave(0)], ""),
            ("velocidade", |l| vec![l.botoes["Velocidade"]], "a6_velocidade"),
            ("suave", |l| vec![l.botoes["Suave"]], "a7_suave"),
            ("ok", |l| vec![l.botoes["ok do cartão"]], ""),
            ("mais opções", |l| vec![l.botoes["Mais"]], "a8_mais"),
            ("a 30", |l| vec![l.botoes["câmera a 30"]], "a8b_trinta"),
            ("a 60", |l| vec![l.botoes["câmera a 60"]], "a8c_sessenta"),
            ("no projeto", |l| vec![l.botoes["câmera no projeto"]], ""),
            ("ok", |l| vec![l.botoes["ok do cartão"]], ""),
            ("visor", |l| vec![l.botoes["Visor"]], "b1_visor"),
            ("arrastar a cena", |l| reta(l.canvas.center(), vec2(60.0, 30.0)), "b2_cena"),
            ("visor", |l| vec![l.botoes["Visor"]], ""),
            ("segurar e mover o losango", |l| [vec![l.chave(2); 40], reta(l.chave(2), vec2(-58.0, 0.0))].concat(), "b3_losango"),
            ("tocar no losango", |l| vec![l.chave(1)], "b4_balao"),
            ("copiar", |l| vec![l.botoes["Copiar"]], ""),
            ("tirar keyframe", |l| vec![l.botoes["Keyframe"]], "b5_tirado"),
            ("pôr keyframe", |l| vec![l.botoes["Keyframe"]], ""),
            ("ok", |l| vec![l.botoes["OK"]], "b6_desenhar"),
            ("riscar para fora", |l| reta(l.canvas.center(), vec2(150.0, -150.0)), "b7_fora"),
            ("cabeça da câmera", |l| vec![l.botoes["cabeça da câmera"]], "b8_escolhida"),
            ("cabeça de novo", |l| vec![l.botoes["cabeça da câmera"]], ""),
            ("desligar", |l| vec![l.botoes[t!("Desligar")]], "c1_desligada"),
            ("ligar", |l| vec![l.botoes["cabeça da câmera"]], "c2_ligada"),
            ("cabeça de novo", |l| vec![l.botoes["cabeça da câmera"]], ""),
            ("apagar", |l| vec![l.botoes[t!("Apagar câmera")]], "c3_apagada"),
        ];
        for (nome, lugar, foto) in passos {
            self.em(q, Passo::Toque(nome, lugar));
            q += if nome.contains("segurar") { 80 } else { 36 };
            self.em(q, Passo::Codigo(ver));
            if !foto.is_empty() {
                self.em(q, Passo::Captura(foto));
            }
            q += 3;
        }
        self.em(q, Passo::Codigo(|app, _| {
            let ed = app.editor.as_mut().unwrap();
            ed.desfazer_agora();
            ed.ir_para(0);
            ed.abrir_menu_teste(Some("grade"));
            ed.abrir_menu_teste(None);
            ed.camera_de_teste();
            ed.tocar_teste(true);
        }));
        for foto in ["c4_play", "c5_play", "c6_play"] {
            q += 9;
            self.em(q, Passo::Codigo(ver));
            self.em(q, Passo::Captura(foto));
        }
        self.em(q + 5, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().tocar_teste(false)));
        self.em(q + 12, Passo::Codigo(|app, _| eprintln!("{}", app.editor.as_mut().unwrap().conferir_camera_teste())));
        self.em(q + 20, Passo::Codigo(|_, ctx| ctx.send_viewport_cmd(egui::ViewportCommand::Close)));
    }

    /// `CLIPBOOK_ROTEIRO_AVANCADO=v09a|v09b|v09c`: as novidades da 0.9, uma a uma.
    fn montar_v09(&mut self, parte: &str) {
        type L = crate::editor::Lugares;
        type Lugar = fn(&L) -> Vec<Pos2>;
        fn ver(app: &mut ClipBookApp, _: &egui::Context) {
            let ed = app.editor.as_ref().unwrap();
            eprintln!("  {} | {}", ed.ver_simbolos_teste(), ed.ver_camada_teste());
            let p = &ed.projeto;
            let pastas: Vec<String> = p.simbolos.iter().map(|s| format!("{}{}", s.nome, p.pastas.iter().find(|x| Some(x.id) == s.pasta).map(|x| format!("@{}", x.nome)).unwrap_or_default())).collect();
            if ed.projeto.camera.is_some() { eprintln!("  {}", ed.ver_camera_teste()) }
            if ed.projeto.usa_formato_5() || ed.ver_mover_teste() != "sem mover" { eprintln!("  {} | {}", ed.ver_tween_teste(), ed.ver_mover_teste()) }
            if ed.projeto.usa_formato_5() { eprintln!("  pedaços: {} de {}", ed.pedacos_teste(), ed.projeto.duracao()) }
            if let Some((t, _)) = &app.aviso { eprintln!("  aviso: {t}") }
            eprintln!("  {} | {pastas:?}", ed.regua_teste());
            if let Some(i) = p.camadas.iter().flat_map(|c| &c.celulas).flat_map(|c| &c.simbolos).next() {
                eprintln!("  primeiro: {:?} esc=({:.2},{:.2}) em {:?} pivô {:?}", i.cor, i.sx, i.sy, i.p, i.c);
            }
            let tela = ed.lugares_teste();
            let fora: Vec<_> = tela.botoes.iter().filter(|(n, p)| !n.contains("câmera") && !n.contains("camera") && !n.contains("alça") && !(0.0..=382.0).contains(&p.x)).collect();
            if !fora.is_empty() {
                eprintln!("  !! fora da tela: {fora:?}");
            }
        }
        fn linha(a: Pos2, b: Pos2) -> Vec<Pos2> {
            (0..10).map(|i| a + (b - a) * (i as f32 / 9.0)).collect()
        }
        fn no(l: &L, x: f32, y: f32) -> Pos2 {
            l.canvas.lerp_inside(vec2(x, y))
        }
        fn b(l: &L, nome: &str) -> Vec<Pos2> {
            vec![l.botoes.get(nome).copied().unwrap_or_else(|| {
                eprintln!("  !! sem {nome}");
                Pos2::ZERO
            })]
        }
        /// Puxa a barra deslizante `nome` até `k` (de 0 a 1).
        fn puxar(l: &L, nome: &str, dx: f32) -> Vec<Pos2> {
            let p = b(l, nome)[0];
            linha(p, p + vec2(dx, 0.0))
        }
        fn parado(p: Pos2, ate: Pos2) -> Vec<Pos2> {
            let mut v = vec![p; 90];
            v.extend(linha(p, ate));
            v.extend([ate; 6]);
            v
        }
        fn onda(l: &L, y: f32) -> Vec<Pos2> {
            (0..40).map(|i| i as f32 / 39.0).map(|t| no(l, 0.22 + 0.74 * t, y + 0.07 * (t * 9.0).sin())).collect()
        }
        /// Segura parado até o anel fechar, leva, e fica com o dedo na tela para a foto.
        fn segurar(p: Pos2, d: egui::Vec2) -> Vec<Pos2> {
            let mut v = vec![p; 40];
            v.extend(linha(p, p + d));
            v.extend([p + d; 40]);
            v
        }
        fn linha_e_fica(p: Pos2, d: egui::Vec2) -> Vec<Pos2> {
            let mut v = linha(p, p + d);
            v.extend([p + d; 70]);
            v
        }
        fn laco(l: &L) -> Vec<Pos2> {
            [(0.14, 0.1), (0.43, 0.1), (0.43, 0.97), (0.14, 0.97), (0.14, 0.12)].windows(2).flat_map(|w| linha(no(l, w[0].0, w[0].1), no(l, w[1].0, w[1].1))).collect()
        }
        self.em(5, Passo::Codigo(|app, _| {
            app.config.layout = crate::configuracoes::Layout::Avancado;
            app.aviso = None;
            let ed = app.editor.as_mut().unwrap();
            let p = &mut ed.projeto;
            let (w, h) = (p.largura as f32, p.altura as f32);
            let mut robo = |dx: f32| {
                let mut d = clipbook_nucleo::Desenho::vazio(p.largura, p.altura);
                for y in 0..p.altura {
                    for x in 0..p.largura {
                        let (u, v) = ((x as f32 - (0.28 + dx) * w) / w, (y as f32 - 0.6 * h) / w);
                        let corpo = u.abs() < 0.10 && v.abs() < 0.12;
                        let olho = (u.abs() - 0.045).abs() < 0.018 && (v + 0.05).abs() < 0.018;
                        let antena = u.abs() < 0.008 && (-0.18..-0.11).contains(&v);
                        let cor = if olho { [255, 255, 255, 255] } else if corpo { [230, 110, 50, 255] } else if antena { [40, 40, 40, 255] } else { continue };
                        d.por(x as i32, y as i32, cor);
                    }
                }
                p.adicionar_desenho(d)
            };
            let (a, c) = (robo(0.0), robo(0.4));
            use clipbook_nucleo::Celula;
            p.camadas.truncate(2);
            p.camadas.iter_mut().for_each(|c| c.modo = clipbook_nucleo::ModoMistura::Normal);
            p.camadas[0].celulas = vec![Celula::com(a, 1), Celula::vazia(1), Celula::com(c, 1), Celula::vazia(1), Celula::vazia(1), Celula::vazia(1), Celula::vazia(1), Celula::vazia(1)];
            p.camadas[1].celulas = vec![Celula::vazia(8)];
            p.audios.clear();
            ed.escolher_camada_teste(0);
            ed.ir_para(0);
            ed.usar_ferramenta(Ferramenta::Laco);
        }));
        let mut q = 20;
        let passos: &[(&'static str, Lugar, &'static str)] = match parte {
            // a camada Tweening inteira: criar, andar, puxar o caminho, gráfico, cor, balão
            "v10a" => &[
                ("montar", |_| vec![], ""),
                ("abrir", |l| linha(l.puxador, l.puxador - vec2(0.0, 220.0)), ""),
                ("nova camada", |l| b(l, "nova camada"), "a01_balao"),
                ("tweening", |l| b(l, "Tweening"), ""),
                ("usar symbol", |l| b(l, "ok symbol"), "a02_qual"),
                ("escolher", |_| vec![], "a03_escolhido"),
                ("usar", |l| b(l, "colocar"), "a04_nasceu"),
                ("andar", |l| linha(l.frame(1, 2), l.frame(1, 2) - vec2(230.0, 0.0)), ""),
                ("arrastar", |l| linha(l.botoes["pivô"] + vec2(0.0, 24.0), l.botoes["pivô"] + vec2(70.0, -10.0)), "a05_keyframe"),
                ("frame do meio", |l| linha(l.frame(0, 6), l.frame(0, 6) + vec2(150.0, 0.0)), "a06_no_meio"),
                ("puxar o caminho", |l| linha(l.botoes["bolinha do caminho"], l.botoes["bolinha do caminho"] + vec2(0.0, -60.0)), "a07_curva"),
                ("velocidade", |l| b(l, "Veloc."), "a08_grafico"),
                ("quica", |l| b(l, "Quica"), "a09_quica"),
                ("suave", |l| b(l, "Suave"), ""),
                ("aba posição", |l| b(l, "aba Posição"), ""),
                ("puxar alça", |l| linha(l.botoes["alça 1"], l.botoes["alça 1"] + vec2(60.0, -30.0)), "a10_alca"),
                ("testar", |l| b(l, "Testar"), "a11_testar"),
                ("VOLTAR", |_| vec![], "a12_voltou"),
                ("cor", |l| b(l, "Cor"), "a13_cor"),
                ("VOLTAR", |_| vec![], ""),
                ("mais", |l| b(l, "Mais"), "a14_mais"),
                ("VOLTAR", |_| vec![], ""),
                ("keyframe 1", |l| vec![l.frame(1, 0) - vec2(22.0, 0.0)], ""),
                ("balão", |l| vec![l.frame(1, 0) - vec2(22.0, 0.0)], "a15_balao"),
                ("copiar", |l| b(l, "Copiar"), ""),
                ("ok", |l| b(l, "nome 1"), "a16_saiu"),
                ("desfazer", |_| vec![], "a17_desfeito"),
            ],
            // os quatro pincéis e as quatro borrachas, no modo simples
            "v11a" => &[
                ("iniciante", |_| vec![], ""),
                ("pincel", |_| vec![], ""),
                ("barra", |_| vec![], ""),
                ("tipos", |l| b(l, "tipo de pincel"), "a01_tipos"),
                ("lápis", |l| b(l, "tipo lápis"), "a02_lapis"),
                ("fechar", |l| vec![no(l, 0.5, 1.2)], ""),
                ("traço", |l| onda(l, 0.12), ""),
                ("barra", |_| vec![], ""),
                ("tipos", |l| b(l, "tipo de pincel"), ""),
                ("airbrush", |l| b(l, "tipo airbrush"), ""),
                ("fechar", |l| vec![no(l, 0.5, 1.2)], ""),
                ("traço", |l| onda(l, 0.35), "a03_airbrush"),
                ("pressão por dedo", |_| vec![], ""),
                ("segurar no airbrush", |l| vec![no(l, 0.9, 0.62); 60], "a04_parado"),
                ("barra", |_| vec![], ""),
                ("tipos", |l| b(l, "tipo de pincel"), ""),
                ("texturizado", |l| b(l, "tipo texturizado"), ""),
                ("fechar", |l| vec![no(l, 0.5, 1.2)], ""),
                ("traço", |l| onda(l, 0.6), "a05_seco"),
                ("barra", |_| vec![], ""),
                ("tipos", |l| b(l, "tipo de pincel"), ""),
                ("ajustes", |l| b(l, "tipo texturizado"), "a06_ajustes"),
                ("fechar", |l| vec![no(l, 0.5, 1.2)], ""),
                ("borracha", |_| vec![], ""),
                ("barra", |_| vec![], ""),
                ("tipos", |l| b(l, "tipo de pincel"), "a07_borrachas"),
                ("texturizado", |l| b(l, "tipo texturizado"), ""),
                ("fechar", |l| vec![no(l, 0.5, 1.2)], ""),
                ("traço", |l| onda(l, 0.3), "a08_apagou"),
                ("barra", |_| vec![], ""),
                ("tipos", |l| b(l, "tipo de pincel"), ""),
                ("airbrush", |l| b(l, "tipo airbrush"), ""),
                ("ajustes", |l| b(l, "tipo airbrush"), "a09_ajustes"),
                ("VOLTAR", |_| vec![], "a10_voltou"),
            ],
            // Tweening: fim próprio, cortar, levar, esticar, ímã, End e a trava de eixo
            "v11b" => &[
                ("montar", |_| vec![], ""),
                ("abrir", |l| linha(l.puxador, l.puxador - vec2(0.0, 220.0)), ""),
                ("nova camada", |l| b(l, "nova camada"), ""),
                ("tweening", |l| b(l, "Tweening"), ""),
                ("usar symbol", |l| b(l, "ok symbol"), ""),
                ("escolher", |_| vec![], ""),
                ("usar", |l| b(l, "colocar"), ""),
                ("andar", |l| linha(l.frame(1, 2), l.frame(1, 2) - vec2(290.0, 0.0)), ""),
                ("arrastar", |l| linha(l.botoes["pivô"] + vec2(0.0, 24.0), l.botoes["pivô"] + vec2(90.0, -10.0)), "b01_faixa"),
                ("no meio: rolar", |l| linha_e_fica(pos2(130.0, l.frame(1, 0).y), vec2(232.0, 0.0)), ""),
                ("cortar", |l| b(l, "cortar"), "b02_cortado"),
                ("no meio: rolar um pouco", |l| linha_e_fica(pos2(300.0, l.frame(1, 0).y), vec2(-58.0, 0.0)), ""),
                ("no meio: segurar e levar", |l| segurar(pos2(240.0, l.frame(1, 0).y), vec2(62.0, 0.0)), "b03_levando"),
                ("DESFAZER", |_| vec![], "b04_desfeito"),
                ("no meio: levar um keyframe", |l| segurar(l.frame(1, 4) - vec2(29.0, 0.0), vec2(-60.0, 0.0)), "b05_keyframe"),
                ("no meio: arrastar rápido só rola", |l| linha_e_fica(pos2(300.0, l.frame(1, 0).y), vec2(-150.0, 0.0)), "b05b_rolou"),
                ("no meio: puxar o fim", |l| linha_e_fica(b(l, "aba fim")[0], vec2(60.0, 0.0)), "b06_esticando"),
                ("no meio: ir ao fim", |l| linha_e_fica(pos2(350.0, l.frame(1, 0).y), vec2(-340.0, 0.0)), ""),
                ("keyframe", |l| b(l, "Keyframe"), "b07_keyframe_no_fim"),
                ("eixo", |l| b(l, "eixo"), ""),
                ("no meio: arrastar travado", |l| linha_e_fica(l.botoes["pivô"] + vec2(0.0, 24.0), vec2(-90.0, 34.0)), "b08_eixo"),
                ("lista", |_| vec![], "b09_opcoes"),
                ("VOLTAR", |_| vec![], "b10_final"),
            ],
            // prender, soltar, longe, preso na tela, máscara
            "v10b" => &[
                ("montar", |_| vec![], ""),
                ("abrir", |l| linha(l.puxador, l.puxador - vec2(0.0, 220.0)), ""),
                ("nova camada", |l| b(l, "nova camada"), ""),
                ("tweening", |l| b(l, "Tweening"), ""),
                ("usar symbol", |l| b(l, "ok symbol"), ""),
                ("escolher", |_| vec![], ""),
                ("usar", |l| b(l, "colocar"), ""),
                ("prender", |l| b(l, "Prender"), "b01_prendendo"),
                ("no corpo", |l| vec![no(l, 0.68, 0.6)], "b02_preso"),
                ("ok", |l| b(l, "OK"), ""),
                ("no corpo", |l| vec![no(l, 0.74, 0.7)], "b03_corpo"),
                ("puxar o corpo", |l| linha(l.botoes["pivô"] + vec2(-20.0, 20.0), l.botoes["pivô"] + vec2(20.0, 44.0)), "b04_leva"),
                ("ok", |l| b(l, "OK"), ""),
                ("a cabeça", |l| b(l, "nome 2"), ""),
                ("soltar", |l| b(l, "Soltar"), "b05_solto"),
                ("camada 3", |l| b(l, "nome 3"), ""),
                ("camada 3 de novo", |l| b(l, "nome 3"), "b06_ficha"),
                ("máscara", |l| b(l, "Usar como máscara"), "b07_mascara"),
                ("fora", |l| b(l, "Mostrar fora"), "b08_fora"),
                ("VOLTAR", |_| vec![], "b09_na_tela"),
                ("camada 2", |l| b(l, "nome 2"), "b10_recortada"),
                ("camada 2 de novo", |l| b(l, "nome 2"), "b11_ficha"),
                ("VOLTAR", |_| vec![], ""),
                ("mais da timeline", |l| b(l, "mais da timeline"), ""),
                ("câmera", |l| b(l, "Câmera"), ""),
                ("puxar canto", |l| linha(l.botoes["camera canto"], l.botoes["camera canto"] - vec2(60.0, 34.0)), ""),
                ("camada 1", |l| b(l, "nome 1"), ""),
                ("camada 1 de novo", |l| b(l, "nome 1"), "b12_ficha"),
                ("longe", |l| b(l, "Profundidade"), "b13_longe"),
                ("tela", |l| b(l, "Fixa na tela"), "b14_tela"),
                ("VOLTAR", |_| vec![], "b15_final"),
                ("tocar", |_| vec![], "b16_play"),
                ("parar", |_| vec![], "b17_parou"),
            ],
            // tira fechada, painel das camadas, onion, editar por dentro, sumir, iniciante
            "v10d" => &[
                ("montar", |_| vec![], ""),
                ("abrir", |l| linha(l.puxador, l.puxador - vec2(0.0, 220.0)), ""),
                ("nova camada", |l| b(l, "nova camada"), ""),
                ("tweening", |l| b(l, "Tweening"), ""),
                ("usar symbol", |l| b(l, "ok symbol"), ""),
                ("escolher", |_| vec![], ""),
                ("usar", |l| b(l, "colocar"), ""),
                ("andar", |l| linha(l.frame(1, 2), l.frame(1, 2) - vec2(230.0, 0.0)), ""),
                ("arrastar", |l| linha(l.botoes["pivô"] + vec2(0.0, 24.0), l.botoes["pivô"] + vec2(70.0, -10.0)), ""),
                ("girar", |l| linha(l.alcas[0], l.alcas[0] + vec2(60.0, 40.0)), "d01_girou"),
                ("folhear", |l| linha(l.frame(0, 6), l.frame(0, 6) + vec2(170.0, 0.0)), "d02_fim"),
                ("fechar", |l| linha(l.puxador, l.puxador + vec2(0.0, 260.0)), "d03_fechada"),
                ("onion", |_| vec![], "d04_onion"),
                ("mais", |l| b(l, "Mais"), ""),
                ("sumir", |l| b(l, "Keyframe vazio"), "d05_sumiu"),
                ("abrir", |l| linha(l.puxador, l.puxador - vec2(0.0, 220.0)), "d06_faixa"),
                ("desfazer", |_| vec![], ""),
                ("painel", |l| b(l, "painel das camadas"), "d07_painel"),
                ("VOLTAR", |_| vec![], ""),
                ("mais", |l| b(l, "Mais"), ""),
                ("editar", |l| b(l, "Editar por dentro"), "d08_dentro"),
                ("VOLTAR", |_| vec![], ""),
                ("VOLTAR", |_| vec![], "d09_voltou"),
                ("keyframe", |l| linha(l.frame(1, 0) - vec2(29.0, 0.0), l.frame(1, 1) - vec2(20.0, 0.0)), "d10_levou"),
                ("tocar", |_| vec![], "d11_play"),
                ("parar", |_| vec![], "d12_parou"),
                ("iniciante", |_| vec![], "d13_iniciante"),
            ],
            // mover vários frames
            "v10c" => &[
                ("pincel", |_| vec![], ""),
                ("menu", |l| b(l, "menu de cima"), "m01_menu"),
                ("mover", |l| b(l, "Mover a cena toda"), "m02_mover"),
                ("arrastar", |l| linha(no(l, 0.4, 0.6), no(l, 0.4, 0.6) + vec2(30.0, 20.0)), "m03_andou"),
                ("girar", |l| linha(l.botoes["mover giro"], l.botoes["mover giro"] + vec2(60.0, 20.0)), "m04_girou"),
                ("tamanho", |l| linha(l.botoes["mover tamanho"], l.botoes["mover tamanho"] - vec2(40.0, 20.0)), "m05_menor"),
                ("frame 3", |l| vec![l.frame(0, 2)], "m06_outro_frame"),
                ("ok", |l| b(l, "OK"), "m07_pronto"),
                ("desfazer", |_| vec![], "m08_desfeito"),
                ("abrir", |l| linha(l.puxador, l.puxador - vec2(0.0, 220.0)), ""),
                ("selecionar", |l| vec![l.selecionar], ""),
                ("marcar frames", |l| linha(l.frame(0, 0), l.frame(0, 1)), "m09_marcados"),
                ("mover", |l| b(l, "marcados mover"), "m10_mover"),
                ("arrastar", |l| linha(no(l, 0.4, 0.6), no(l, 0.4, 0.6) + vec2(40.0, 0.0)), "m11_andou"),
                ("nome 1", |l| b(l, "nome 1"), "m12_fica"),
                ("nome 1", |l| b(l, "nome 1"), ""),
                ("ok", |l| b(l, "OK"), "m13_pronto"),
                ("VOLTAR", |_| vec![], "m14_voltar"),
                ("VOLTAR", |_| vec![], "m15_voltar"),
            ],
            // régua, laço, esticar, barra de cima, arrastar frames
            "v09a" => &[
                ("laço", laco, "a01_laco"),
                ("esticar para o lado", |l| linha(l.botoes["alça →"], l.botoes["alça →"] + vec2(60.0, 0.0)), "a02_esticado"),
                ("esticar para cima", |l| linha(l.botoes["alça ↑"], l.botoes["alça ↑"] + vec2(0.0, 30.0)), "a03_cima"),
                ("segurar e puxar o pivô", |l| parado(l.botoes["pivô"], l.botoes["alça ↙"]), "a04_pivo"),
                ("girar em volta do pivô", |l| linha(l.alcas[0], l.alcas[0] + vec2(50.0, 30.0)), "a05_giro"),
                ("desfazer o giro", |l| b(l, "desfazer"), "a06_desfeito"),
                ("copiar", |l| b(l, "copiar seleção"), "a07_copiado"),
                ("confirmar fora", |l| vec![no(l, 0.97, 0.06)], ""),
                ("colar", |l| b(l, "colar seleção"), "a08_colado"),
                ("confirmar fora", |l| vec![no(l, 0.97, 0.06)], ""),
                ("régua", |l| b(l, "régua"), "a09_regua"),
                ("elipse", |l| b(l, "régua elipse"), "a10_elipse"),
                ("pincel", |_| vec![], ""),
                ("segurar e puxar a régua", |l| parado(l.botoes["régua largura"], l.botoes["régua largura"] + vec2(25.0, 0.0)), "a11_larga"),
                ("traço na régua", |l| { let (c, w, h) = (l.botoes["régua lugar"], l.botoes["régua largura"], l.botoes["régua altura"]); let (rx, ry) = ((w.x - c.x).abs(), (h.y - c.y).abs()); (0..40).map(|i| { let a = 0.6 + i as f32 / 39.0 * 4.6; c + vec2(a.cos() * (rx + 3.0), a.sin() * (ry + 3.0)) }).collect() }, "a12_traco"),
                ("números", |l| b(l, "régua números"), "a13_numeros"),
                ("fechar", |_| vec![pos2(190.0, 60.0)], ""),
                ("guardar régua", |l| b(l, "régua guardar"), ""),
                ("abrir a timeline", |l| linha(l.puxador, l.puxador - vec2(0.0, 110.0)), "a14_timeline"),
                ("menu do frame", |l| b(l, "menu do frame"), "a15_menu"),
                ("fechar", |_| vec![pos2(190.0, 200.0)], ""),
                ("segurar e levar", |l| parado(l.frame(0, 0), l.frame(0, 3)), "a16_levado"),
                ("segurar e levar para a outra camada", |l| parado(l.frame(0, 2), l.frame(1, 1)), "a17_outra"),
                ("desfazer", |l| b(l, "desfazer"), "a18_desfeito"),
                ("camada 1", |l| vec![l.frame(0, 1)], ""),
                ("fechar a timeline", |l| linha(l.puxador, l.puxador + vec2(0.0, 300.0)), "a19_fechada"),
                ("tira: segurar e levar", |l| { let p = pos2(191.0, l.botoes["menu do frame"].y + 60.0); parado(p, p + vec2(100.0, 0.0)) }, "a20_tira"),
                ("tira: folhear", |l| { let p = pos2(191.0, l.botoes["menu do frame"].y + 60.0); linha(p, p - vec2(50.0, 0.0)) }, "a21_tira"),
                ("menu da tira", |l| b(l, "menu do frame"), "a22_menu"),
            ],
            // cartões do symbol
            "v09b" => &[
                ("laço", laco, ""),
                ("virar symbol", |l| b(l, "aba"), ""),
                ("criar", |l| b(l, "criar"), "b01_barra"),
                ("cor", |l| b(l, "Cor"), "b02_cor"),
                ("brilho", |l| puxar(l, "Brilho", 30.0), ""),
                ("tinta", |l| puxar(l, "Tinta", 60.0), "b03_tinta"),
                ("canais", |l| b(l, "Cor por canal"), "b04_canais"),
                ("filtros", |l| b(l, "Filtros"), "b05_filtros"),
                ("sombra", |l| b(l, "Sombra"), "b06_sombra"),
                ("só a sombra", |l| b(l, "Só a sombra"), "b07_so"),
                ("só a sombra", |l| b(l, "Só a sombra"), ""),
                ("sombra", |l| b(l, "Sombra"), ""),
                ("brilho", |l| b(l, "Brilho em volta"), "b08_brilho"),
                ("brilho fora", |l| b(l, "Brilho em volta"), ""),
                ("desfoque", |l| b(l, "Desfoque"), "b09_desfoque"),
                ("copiar filtros", |l| b(l, "Copiar filtros"), "b10_copiado"),
                ("forma", |l| b(l, "Forma"), "b11_forma"),
                ("perspectiva", |l| b(l, "Perspectiva"), ""),
                ("canto", |l| linha(l.pontos[0], l.pontos[0] + vec2(20.0, 14.0)), "b12_canto"),
                ("normal", |l| b(l, "Normal"), ""),
                ("frames", |l| b(l, "Frames"), "b13_frames"),
                ("mais", |l| b(l, "Mais"), "b14_mais"),
                ("clipe", |l| b(l, "Clipe"), "b15_clipe"),
                ("preso em", |l| b(l, "Preso em"), "b16_prender"),
                ("prender na camada 2", |l| b(l, "prender 1"), "b17_preso"),
                ("fechar", |_| vec![pos2(190.0, 60.0)], "b18_fechado"),
                ("esticar", |l| linha(l.botoes["alça →"], l.botoes["alça →"] + vec2(50.0, 0.0)), "b19_esticado"),
                ("pivô", |l| linha(l.botoes["pivô"], l.botoes["pivô"] + vec2(0.0, 40.0)), "b20_pivo"),
                ("pivô dois toques", |l| { let p = l.botoes["pivô"]; vec![p] }, ""),
                ("editar", |l| b(l, "Editar"), "b21_dentro"),
                ("ok", |l| b(l, "ok symbol"), "b22_fora"),
                ("ok", |l| b(l, "OK"), "b23_fim"),
            ],
            // Animador Iniciante: segurar abre o menu, e a tira folheia
            "v09f" => &[
                ("iniciante", |_| vec![], "f01_tela"),
                ("segurar", |_| vec![pos2(191.0, 750.0); 60], "f02_menu"),
                ("fechar", |_| vec![pos2(190.0, 200.0)], ""),
                ("folhear", |_| linha(pos2(300.0, 750.0), pos2(150.0, 750.0)), "f03_folheou"),
                ("laço", laco, ""),
                ("virar symbol", |l| b(l, "aba"), ""),
                ("criar", |l| b(l, "criar"), "f04_symbol"),
                ("frames", |l| b(l, "Cor"), "f05_cor"),
            ],
            // symbol com 4 frames dentro, preso em outra camada
            "v09d" => &[
                ("montar", |_| vec![], ""),
                ("abrir a timeline", |l| linha(l.puxador, l.puxador - vec2(0.0, 110.0)), "d01_montado"),
                ("tocar no symbol", |l| vec![no(l, 0.3, 0.6)], "d02_escolhido"),
                ("frames", |l| b(l, "Frames"), "d03_frames"),
                ("frame 3 de dentro", |l| b(l, "dentro 3"), "d04_trocado"),
                ("avançar", |l| b(l, "Avançar ao escolher"), ""),
                ("frame 2 de dentro", |l| b(l, "dentro 2"), "d05_avancou"),
                ("fechar", |l| b(l, "Frames"), ""),
                ("mais", |l| b(l, "Mais"), "d06_mais"),
                ("clipe", |l| b(l, "Clipe"), "d07_clipe"),
                ("2x", |l| b(l, "2×"), ""),
                ("preso em", |l| b(l, "Preso em"), "d08_lista"),
                ("prender", |l| b(l, "prender 1"), "d09_preso"),
                ("ok", |l| b(l, "OK"), ""),
                ("tocar no pai", |l| vec![no(l, 0.7, 0.6)], "d10_pai"),
                ("mover o pai", |l| linha(no(l, 0.63, 0.7), no(l, 0.68, 0.5)), "d11_movido"),
                ("girar o pai", |l| linha(l.alcas[0], l.alcas[0] + vec2(30.0, 12.0)), "d12_girado"),
                ("esticar o pai", |l| linha(l.botoes["alça →"], l.botoes["alça →"] + vec2(25.0, 10.0)), "d13_esticado"),
                ("desfazer", |l| b(l, "desfazer"), ""),
                ("desfazer", |l| b(l, "desfazer"), ""),
                ("desfazer", |l| b(l, "desfazer"), "d14_desfeito"),
            ],
            // Inbetween de symbols (giro, curva, cor) e a velocidade "Sua" da câmera
            "v09e" => &[
                ("montar inbetween", |_| vec![], ""),
                ("abrir a timeline", |l| linha(l.puxador, l.puxador - vec2(0.0, 110.0)), "e01_montado"),
                ("inbetween", |l| vec![l.inbetween], ""),
                ("frame B", |l| vec![l.frame(0, 2)], "e02_reta"),
                ("tocar na linha", |l| vec![l.pontos[0] + (l.pontos[1] - l.pontos[0]) * 0.5], ""),
                ("adicionar ponto", |l| vec![l.balao.center()], ""),
                ("arrastar ponto", |l| linha(l.pontos[1], l.pontos[1] + vec2(0.0, -70.0)), "e03_curva"),
                ("adicionar frames", |l| vec![l.canto.right_center() - vec2(40.0, 0.0)], ""),
                ("mais um", |l| vec![l.canto.right_center() - vec2(24.0, 0.0)], ""),
                ("mais um", |l| vec![l.canto.right_center() - vec2(24.0, 0.0)], ""),
                ("mais um", |l| vec![l.canto.right_center() - vec2(24.0, 0.0)], "e04_frames"),
                ("giro", |l| b(l, "giro"), "e05_giro"),
                ("seguir", |l| b(l, "Seguir a curva"), "e06_seguir"),
                ("ok", |l| vec![l.ok], "e07_visto"),
                ("pronto", |l| vec![l.pronto], "e08_pronto"),
                ("frame 4", |l| vec![l.frame(0, 2)], "e09_frame"),
                ("mais da timeline", |l| b(l, "mais da timeline"), ""),
                ("nova", |l| b(l, "nova camada"), ""),
                ("câmera", |l| b(l, "Câmera"), ""),
                ("cabeça", |l| b(l, "cabeça da câmera"), "e09b_projeto"),
                ("a 60", |l| b(l, "câmera a 60"), "e09c_sessenta"),
                ("ok do cartão", |l| b(l, "ok do cartão"), ""),
                ("puxar canto", |l| linha(l.botoes["camera canto"], l.botoes["camera canto"] - vec2(50.0, 28.0)), ""),
                ("sem ímã", |l| b(l, "ímã"), ""),
                ("folhear solto", |l| linha(l.frame(0, 1), l.frame(0, 1) - vec2(105.0, 0.0)), "e10_solto"),
                ("puxar corpo", |l| linha(l.botoes["camera centro"], l.botoes["camera centro"] + vec2(40.0, 30.0)), "e11_keyframe"),
                ("voltar", |l| linha(l.frame(0, 2), l.frame(0, 2) + vec2(70.0, 0.0)), ""),
                ("velocidade", |l| b(l, "Velocidade"), ""),
                ("sua", |l| b(l, "Sua"), "e12_sua"),
                ("puxar o gráfico", |l| linha(l.botoes["gráfico"], l.botoes["gráfico"] + vec2(60.0, 35.0)), "e13_grafico"),
                ("testar", |l| b(l, "Testar"), "e14_testar"),
            ],
            // biblioteca, outro projeto, Inbetween com curva, câmera
            _ => &[
                ("laço", laco, ""),
                ("virar symbol", |l| b(l, "aba"), ""),
                ("criar", |l| b(l, "criar"), ""),
                ("ok", |l| b(l, "OK"), ""),
                ("menu", |l| b(l, "menu de cima"), "c01_menu"),
                ("biblioteca", |_| vec![], "c02_biblioteca"),
                ("nova pasta", |l| b(l, "+ Nova pasta"), "c03_nome"),
                ("criar pasta", |l| b(l, "criar"), "c04_dentro_da_pasta"),
                ("sair", |l| b(l, "sair da pasta"), "c05_pastas"),
                ("escolher", |_| vec![], ""),
                ("mover", |l| b(l, "bib mover"), "c06_mover"),
                ("para a pasta", |l| b(l, "mover 1"), "c07_movido"),
                ("sair", |l| b(l, "sair da pasta"), ""),
                ("trazer", |l| b(l, "Trazer de outro projeto"), "c08_projetos"),
                ("primeiro projeto", |l| b(l, "trazer projeto 1"), "c09_symbols"),
                ("marcar todos", |l| vec![b(l, "trazer marcados")[0]], ""),
                ("marcar", |_| vec![], "c10_marcados"),
                ("trazer", |l| b(l, "trazer marcados"), "c11_repetidos"),
                ("os dois", |l| b(l, "Ficar com os dois"), "c12_trazidos"),
                ("trazer de novo", |l| b(l, "Trazer de outro projeto"), ""),
                ("primeiro projeto", |l| b(l, "trazer projeto 1"), ""),
                ("marcar", |_| vec![], ""),
                ("trazer de novo", |l| b(l, "trazer marcados"), "c13_repetidos"),
                ("os dois", |l| b(l, "Ficar com os dois"), "c14_dois"),
            ],
        };
        for &(nome, lugar, foto) in passos {
            match nome {
                "pincel" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().usar_ferramenta(Ferramenta::Pincel))),
                "pressão por dedo" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().tinta_mut().pressao_dedo = true)),
                "barra" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().mostrar_barra_teste(true))),
                "borracha" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().usar_ferramenta(Ferramenta::Borracha))),
                "montar" => self.em(q, Passo::Codigo(|app, _| {
                    use clipbook_nucleo::{Celula, Instancia, Simbolo};
                    let ed = app.editor.as_mut().unwrap();
                    let p = &mut ed.projeto;
                    let cabeca = p.camadas[0].celulas[0].desenho.unwrap();
                    let outro = p.camadas[0].celulas[2].desenho.unwrap();
                    let (w, h) = (p.largura as f64, p.altura as f64);
                    let mut dentro = clipbook_nucleo::Camada::nova(77, "Camada 1");
                    for n in 0..4 {
                        let mut d = p.desenhos[&cabeca].clone();
                        for y in 0..30 {
                            for x in 0..60 {
                                d.por((w * 0.25) as i32 + x, (h * 0.66) as i32 + y + n * 18, [60, 60 * n as u8, 200, 255]);
                            }
                        }
                        let id = p.adicionar_desenho(d);
                        dentro.celulas.push(Celula::com(id, 1));
                    }
                    let mut corpo = dentro.clone();
                    corpo.celulas = vec![Celula::com(outro, 1)];
                    p.simbolos = vec![Simbolo { id: 901, nome: "Cabeça".into(), camadas: vec![dentro], pasta: None }, Simbolo { id: 902, nome: "Corpo".into(), camadas: vec![corpo], pasta: None }];
                    for (c, id, x) in [(0, 901, 0.28), (1, 902, 0.68)] {
                        let mut cel = Celula::vazia(8);
                        cel.simbolos.push(Instancia::nova(id, [w * x, h * 0.6]));
                        p.camadas[c].celulas = vec![cel];
                    }
                    ed.refazer_tudo_teste();
                })),
                "iniciante" => self.em(q, Passo::Codigo(|app, _| app.config.layout = crate::configuracoes::Layout::Iniciante)),
                "montar inbetween" => self.em(q, Passo::Codigo(|app, _| {
                    use clipbook_nucleo::{Celula, Instancia, Simbolo};
                    let ed = app.editor.as_mut().unwrap();
                    let p = &mut ed.projeto;
                    let robo = p.camadas[0].celulas[0].desenho.unwrap();
                    let (w, h) = (p.largura as f64, p.altura as f64);
                    let mut dentro = clipbook_nucleo::Camada::nova(77, "Camada 1");
                    dentro.celulas = vec![Celula::com(robo, 1)];
                    p.simbolos = vec![Simbolo { id: 901, nome: "Robô".into(), camadas: vec![dentro], pasta: None }];
                    let posto = |x: f64, rot: f64, brilho: f64, forca: f64, desfoque: f64| {
                        let mut i = Instancia::nova(901, [w * 0.28, h * 0.6]);
                        (i.p, i.rot, i.cor.brilho, i.cor.forca, i.sx, i.sy) = ([w * x, h * 0.65], rot, brilho, forca, 0.6, 0.6);
                        i.cor.tinta = [40, 90, 255];
                        (i.filtros.desfoque.ligado, i.filtros.desfoque.tamanho) = (desfoque > 0.0, desfoque);
                        let mut c = Celula::vazia(1);
                        c.simbolos.push(i);
                        c
                    };
                    p.camadas.truncate(1);
                    p.camadas[0].celulas = vec![posto(0.15, 0.0, 0.0, 0.0, 0.0), Celula::vazia(1), posto(0.8, 0.0, 0.2, 0.9, 12.0), Celula::vazia(3)];
                    ed.refazer_tudo_teste();
                })),
                "VOLTAR" => self.em(q, Passo::Codigo(|app, ctx| app.voltar(ctx))),
                "onion" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().ligar_onion_teste())),
                "tocar" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().tocar_teste(true))),
                "parar" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().tocar_teste(false))),
                "desfazer" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().desfazer_agora())),
                "biblioteca" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().abrir_menu_teste(Some("biblioteca")))),
                "escolher" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().biblioteca_teste())),
                "marcar" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().trazer_teste())),
                "DESFAZER" => self.em(q, Passo::Codigo(|app, c| app.editor.as_mut().unwrap().desfazer(c.input(|i| i.time)))),
                "lista" => self.em(q, Passo::Codigo(|app, _| app.editor.as_mut().unwrap().abrir_menu_teste(Some("lista")))),
                _ if nome.starts_with("no meio") => {
                    self.em(q, Passo::Toque(nome, lugar));
                    if !foto.is_empty() {
                        self.em(q + 66, Passo::Captura(foto));
                    }
                    q += 105;
                    self.em(q, Passo::Codigo(ver));
                    continue;
                }
                _ => self.em(q, Passo::Toque(nome, lugar)),
            }
            q += if nome.contains("segurar") { 150 } else if nome == "laço" || nome.ends_with("airbrush") || nome.contains("traço") { 75 } else { 46 };
            self.em(q, Passo::Codigo(ver));
            if !foto.is_empty() {
                self.em(q, Passo::Captura(foto));
            }
            q += 3;
        }
        self.em(q + 20, Passo::Codigo(|_, ctx| ctx.send_viewport_cmd(egui::ViewportCommand::Close)));
    }

    /// `CLIPBOOK_ROTEIRO_AVANCADO=fotos`: uma foto de cada tela, para comparar com a prévia da 1.0.
    fn montar_fotos(&mut self) {
        let mut q = 5;
        let passos: [(fn(&mut ClipBookApp, &egui::Context), &'static str); 32] = [
            (|app, _| {
                app.aviso = None;
                let ed = app.editor.as_mut().unwrap();
                ed.ir_para(3);
            }, "f01_editor"),
            (|app, _| app.editor.as_mut().unwrap().abrir_painel_pincel(), "f02_pincel"),
            (|app, _| {
                let ed = app.editor.as_mut().unwrap();
                ed.usar_ferramenta(Ferramenta::Pincel);
                ed.fechar_painel_teste();
                ed.abrir_seletor_cor_teste(true);
            }, "f03_cor"),
            (|app, _| {
                let ed = app.editor.as_mut().unwrap();
                ed.abrir_seletor_cor_teste(false);
                ed.abrir_painel_camadas(true);
            }, "f04_camadas"),
            (|app, _| {
                let ed = app.editor.as_mut().unwrap();
                ed.abrir_painel_camadas(false);
                ed.escolher_camada_teste(0);
                ed.cortar_fundo_teste(8);
                ed.abrir_fundo_teste(true);
            }, "f05_background"),
            (|app, _| {
                let ed = app.editor.as_mut().unwrap();
                ed.abrir_fundo_teste(false);
                ed.escolher_camada_teste(1);
                ed.ligar_onion_teste();
                ed.abrir_onion_teste(true);
            }, "f06_onion"),
            (|app, _| {
                let ed = app.editor.as_mut().unwrap();
                ed.abrir_onion_teste(false);
                ed.abrir_menu_teste(Some("lista"));
            }, "f07_menu"),
            (|app, _| {
                app.config.layout = crate::configuracoes::Layout::Avancado;
                let ed = app.editor.as_mut().unwrap();
                ed.abrir_menu_teste(None);
                ed.abrir_linhas_teste();
            }, "f08_timeline"),
            (|app, _| app.editor.as_mut().unwrap().usar_ferramenta(Ferramenta::Laco), "f09_laco"),
            (|app, _| app.editor.as_mut().unwrap().tweening_teste(true), "f13_tween_desenhando"),
            (|app, _| app.editor.as_mut().unwrap().nome_do_animado_teste(), "f26_nome_do_animado"),
            (|app, _| app.editor.as_mut().unwrap().tweening_teste(false), "f14_tween_animar"),
            (|app, _| app.editor.as_mut().unwrap().dentro_com_onion_teste(1.0), "f27_onion_dentro"),
            (|app, _| app.editor.as_mut().unwrap().dentro_com_onion_teste(40.0), "f28_zoom"),
            (|app, _| {
                let ed = app.editor.as_mut().unwrap();
                ed.sair_de_dentro_teste();
                ed.biblioteca_marcando_teste(false)
            }, "f15_biblioteca_marcando"),
            (|app, _| {
                let ed = app.editor.as_mut().unwrap();
                ed.abrir_menu_teste(None);
                ed.clipe_teste(true, 0);
                app.aviso = None;
            }, "f29_clipe_mais"),
            (|app, _| app.editor.as_mut().unwrap().clipe_teste(false, 0), "f30_clipe_1"),
            (|app, _| app.editor.as_mut().unwrap().clipe_teste(false, 1), "f31_clipe_2"),
            (|app, _| app.editor.as_mut().unwrap().clipe_teste(false, 3), "f32_clipe_fim"),
            (|app, _| app.editor.as_mut().unwrap().biblioteca_marcando_teste(true), "f16_spritesheet"),
            (|app, _| {
                let ed = app.editor.as_mut().unwrap();
                ed.abrir_menu_teste(None);
                ed.ir_para(2);
                ed.gravador_teste("escolher");
            }, "f21_gravador_escolher"),
            (|app, _| app.editor.as_mut().unwrap().gravador_teste("permissao"), "f22_gravador_permissao"),
            (|app, _| app.editor.as_mut().unwrap().gravador_teste("contar"), "f23_gravador_contagem"),
            (|app, _| {
                let ed = app.editor.as_mut().unwrap();
                ed.gravador_teste("fechar");
                ed.gravador_teste("gravar");
            }, "f24_gravador_gravando"),
            (|app, _| app.editor.as_mut().unwrap().gravador_teste("parar"), "f25_gravador_revisar"),
            (|app, ctx| {
                app.editor.as_mut().unwrap().gravador_teste("fechar");
                app.editor.as_mut().unwrap().abrir_menu_teste(None);
                app.abrir_exportar_teste(ctx);
            }, "f10_exportar"),
            (|app, ctx| {
                app.fechar_exportar_teste();
                app.fechar_editor(ctx);
            }, "f11_projetos"),
            (|app, _| app.tela_config = true, "f12_configuracoes"),
            (|app, _| {
                app.tela_config = false;
                app.introducao = Some(crate::introducao::Introducao::new());
            }, "f17_intro1"),
            (|app, _| app.introducao.as_mut().unwrap().ir_teste(1), "f18_intro2"),
            (|app, _| app.introducao.as_mut().unwrap().ir_teste(2), "f19_intro3"),
            (|app, _| app.introducao.as_mut().unwrap().ir_teste(3), "f20_intro4"),
        ];
        for (f, foto) in passos {
            self.em(q, Passo::Codigo(f));
            q += 40;
            self.em(q, Passo::Captura(foto));
            q += 4;
        }
        self.em(q + 10, Passo::Codigo(|_, ctx| ctx.send_viewport_cmd(egui::ViewportCommand::Close)));
    }

    fn capturar(&self, ctx: &egui::Context, nome: &str) {
        let caminho = self.pasta.join(format!("{nome}.png"));
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img: Arc<ColorImage>| {
            let px: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
            let d = clipbook_nucleo::Desenho::de_px(img.resolution()[0] as u32, img.resolution()[1] as u32, &px);
            if let Ok(png) = clipbook_arquivo::png_codificar(&d) {
                let _ = std::fs::write(&caminho, png);
                eprintln!("captura: {}", caminho.display());
            }
        })));
    }

    /// `CLIPBOOK_TEXTOS=arquivo`: anota tudo o que aparece escrito na tela, uma vez cada.
    pub fn anotar_textos(ctx: &egui::Context) {
        fn textos(s: &egui::Shape, v: &mut std::collections::BTreeSet<String>) {
            match s {
                egui::Shape::Text(t) => {
                    v.insert(t.galley.text().replace('\n', "\\n"));
                }
                egui::Shape::Vec(s) => s.iter().for_each(|s| textos(s, v)),
                _ => {}
            }
        }
        static VISTOS: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
        let Some(arquivo) = std::env::var_os("CLIPBOOK_TEXTOS") else { return };
        let camadas: Vec<_> = ctx.memory(|m| m.layer_ids().collect());
        let mut v = VISTOS.lock().unwrap();
        let antes = v.len();
        ctx.graphics(|g| camadas.iter().filter_map(|c| g.get(*c)).for_each(|l| l.all_entries().for_each(|s| textos(&s.shape, &mut v))));
        if v.len() > antes {
            let _ = std::fs::write(arquivo, v.iter().cloned().collect::<Vec<_>>().join("\n"));
        }
    }

    pub fn passo(&mut self, app: &mut ClipBookApp, ctx: &egui::Context) {
        if !self.montado {
            if let Ok(v) = std::env::var("CLIPBOOK_ROTEIRO_AVANCADO").and_then(|v| if v.starts_with("v09") || v.starts_with("v10") || v.starts_with("v11") { Ok(v) } else { Err(std::env::VarError::NotPresent) }) {
                self.montar_v09(&v);
            } else if std::env::var("CLIPBOOK_ROTEIRO_AVANCADO").is_ok_and(|v| v == "fotos") {
                self.montar_fotos();
            } else if std::env::var("CLIPBOOK_ROTEIRO_AVANCADO").is_ok_and(|v| v == "barra") {
                self.montar_barra();
            } else if std::env::var("CLIPBOOK_ROTEIRO_AVANCADO").is_ok_and(|v| v == "inbetween") {
                self.montar_inbetween();
            } else if std::env::var("CLIPBOOK_ROTEIRO_AVANCADO").is_ok_and(|v| v == "camera") {
                self.montar_camera();
            } else if std::env::var("CLIPBOOK_ROTEIRO_AVANCADO").is_ok_and(|v| v == "symbols") {
                self.montar_symbols();
            } else if std::env::var_os("CLIPBOOK_ROTEIRO_AVANCADO").is_some() {
                self.montar_avancado();
            } else {
                self.montar(ctx.content_rect().center());
            }
            self.montado = true;
        }
        self.quadro += 1;
        // a tela do celular tem 382 dp de largura, qualquer que seja a janela do PC
        let w = ctx.content_rect().width();
        if (w - 382.0).abs() > 1.0 && self.quadro < 4 {
            ctx.set_zoom_factor(ctx.zoom_factor() * w / 382.0);
        }
        ctx.request_repaint();
        for p in self.passos.remove(&self.quadro).unwrap_or_default() {
            match p {
                Passo::Evento(e) => self.eventos.push(e),
                Passo::Captura(nome) => self.capturar(ctx, nome),
                Passo::Codigo(f) => f(app, ctx),
                Passo::Toque(nome, f) => {
                    let mut l = app.editor.as_ref().unwrap().lugares_teste();
                    l.botoes.extend(crate::editor::linhas_da_tela(ctx));
                    let pts = f(&l);
                    eprintln!("> {nome} {:?}", pts[0]);
                    if pts.len() == 1 {
                        self.tocar(self.quadro + 1, pts[0]);
                    } else {
                        self.arrastar(self.quadro + 1, &pts);
                    }
                }
                Passo::Segurar(f) => {
                    let p = f(&app.editor.as_ref().unwrap().lugares_teste());
                    self.em(self.quadro + 1, Passo::Evento(Event::PointerMoved(p)));
                    self.em(self.quadro + 2, Passo::Evento(apertar(p, true)));
                    self.em(self.quadro + 60, Passo::Evento(apertar(p, false)));
                }
            }
        }
    }
}

/// WAV mono 16 bits com um seno de 440 Hz (para testar o áudio).
fn wav_seno(taxa: u32, segundos: f32) -> Vec<u8> {
    let n = (taxa as f32 * segundos) as u32;
    let mut dados = Vec::new();
    for i in 0..n {
        let v = ((i as f32 / taxa as f32 * 440.0 * std::f32::consts::TAU).sin() * 8000.0) as i16;
        dados.extend_from_slice(&v.to_le_bytes());
    }
    let mut w = Vec::new();
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + dados.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&taxa.to_le_bytes());
    w.extend_from_slice(&(taxa * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(dados.len() as u32).to_le_bytes());
    w.extend_from_slice(&dados);
    w
}
