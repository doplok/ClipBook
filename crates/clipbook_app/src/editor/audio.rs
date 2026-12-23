//! Áudio no editor: adicionar faixas, painel de ajustes e forma de onda.

use clipbook_audio::{adivinhar_extensao, decodificar};

use clipbook_nucleo::{arquivos_usados, lugar_livre, MAX_ARQUIVOS_AUDIO, MAX_TRECHOS};

use super::Editor;

pub(super) mod gravador;
pub(super) mod linha_do_tempo;
pub(super) use linha_do_tempo::PISTAS_MAX;

/// `true` se os bytes parecem um arquivo de áudio que sabemos abrir.
pub fn parece_audio(bytes: &[u8]) -> bool {
    adivinhar_extensao(bytes) != "bin"
}

impl Editor {
    /// Aviso de que não cabe mais um áudio no projeto.
    pub(super) fn limite_audio(&self, arquivo_novo: bool) -> Option<String> {
        let v = &self.projeto.audios;
        if arquivo_novo && arquivos_usados(v) >= MAX_ARQUIVOS_AUDIO {
            return Some(tf!("Limite de {MAX_ARQUIVOS_AUDIO} arquivos de áudio por projeto.", MAX_ARQUIVOS_AUDIO = MAX_ARQUIVOS_AUDIO));
        }
        (v.len() >= MAX_TRECHOS).then(|| tf!("Limite de {MAX_TRECHOS} pedaços de áudio por projeto.", MAX_TRECHOS = MAX_TRECHOS))
    }

    /// Adiciona um áudio no frame atual, ou no primeiro espaço livre depois dele.
    /// Devolve a mensagem para o usuário.
    pub fn adicionar_audio(&mut self, nome: &str, bytes: Vec<u8>) -> String {
        // o áudio é da cena: sai do symbol que estiver aberto
        while self.sair_do_simbolo() {}
        let ext = adivinhar_extensao(&bytes);
        let som = match decodificar(&bytes, Some(ext)) {
            Ok(s) => s,
            Err(e) => return tf!("Não foi possível abrir o áudio: {e}", e = e),
        };
        self.cancelar_inbetween();
        let pedida = self.audio.pista_pedida.take();
        if let Some(a) = self.limite_audio(true) {
            return a;
        }
        let nome = nome.rsplit(['/', '\\']).next().unwrap_or(nome);
        let nome = nome.rsplit_once('.').map(|(a, _)| a).unwrap_or(nome);
        let nome = if nome.trim().is_empty() { t!("Áudio") } else { nome.trim() };
        let inicio = self.frame as f64 / self.projeto.fps.max(1) as f64;
        let duracao = som.duracao();
        let agora = self.agora;
        // a pista do "+" tocado, ou a primeira sem nada tocando nesse trecho
        let destravada = |k: &u8| !self.audio.travadas[*k as usize];
        let lugar = |k: u8| lugar_livre(&self.projeto.audios, k, inicio, duracao, self.projeto.fps as u32);
        let pistas = || (0..PISTAS_MAX as u8).filter(destravada);
        let Some(pista) = pedida.filter(destravada).or_else(|| pistas().find(|&k| lugar(k) == inicio)).or_else(|| pistas().next()) else {
            return t!("Todas as camadas de áudio estão travadas.").into();
        };
        let (pedido, inicio) = (inicio, lugar(pista));
        self.audio_sel = self.historico.audios(&mut self.projeto, |p| {
            let i = p.adicionar_audio(nome, ext, bytes, inicio, duracao);
            p.audios[i].pista = pista;
            i
        });
        self.mudou_estrutura(agora);
        if self.layout == crate::configuracoes::Layout::Avancado {
            self.abrir_linhas(true);
        } else {
            self.painel_audio = true;
        }
        let fim_anim = self.projeto.duracao_segundos();
        let mut msg = tf!("Áudio \"{nome}\" adicionado ({:.1} s).", duracao, nome = nome);
        if inicio != pedido {
            // não coube no triângulo: a timeline vai até onde ele ficou
            let f = (inicio * self.projeto.fps.max(1) as f64).round() as u32;
            msg.push_str(&format!("\nAli já havia um áudio, então ele começa no frame {}.", f + 1));
            self.ir_para(f);
        }
        if inicio + duracao > fim_anim + 0.5 {
            msg.push_str(&tf!("\nA animação tem {:.1} s: o resto do áudio só toca se você adicionar frames.",
                fim_anim
            ));
        }
        msg
    }

    /// Ganchos do roteiro de teste.
    pub fn abrir_painel_audio(&mut self) {
        self.painel_audio = true;
    }
    pub fn fechar_painel_audio(&mut self) {
        self.painel_audio = false;
    }
    pub fn pedir_pista_teste(&mut self, k: u8) {
        self.audio.pista_pedida = Some(k);
    }
    pub fn alternar_play(&mut self) {
        self.tocando = !self.tocando;
    }
    pub fn info_audio(&self) -> String {
        format!(
            "frame={} tocando={} relogio_audio={} tempo={:?} erro={:?} faixas={:?}",
            self.frame,
            self.tocando,
            self.relogio_audio,
            self.tocador.tempo(),
            self.tocador.erro,
            self.projeto.audios.iter().map(|f| (&f.nome, f.inicio, f.duracao)).collect::<Vec<_>>()
        )
    }
}
