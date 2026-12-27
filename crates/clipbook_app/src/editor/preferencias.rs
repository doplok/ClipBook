//! Preferências do editor que continuam iguais ao fechar e abrir o ClipBook
//! (pincel, borracha, balde, texto, onion, grade, ferramenta). Ficam em
//! `preferencias.json`, na pasta de dados, valendo para todos os projetos.

use std::path::PathBuf;

use clipbook_ferramentas::{OpcoesBalde, OpcoesPincel, OpcoesTexto};
use clipbook_render::OpcoesOnion;
use serde::{Deserialize, Serialize};

use super::{menu::Grade, Editor, Ferramenta};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferencias {
    pub ferramenta: Ferramenta,
    pub pincel: OpcoesPincel,
    pub borracha: OpcoesPincel,
    /// Os ajustes dos outros tipos de pincel e de borracha.
    pub guardados: super::tipos_pincel::Guardados,
    pub balde: OpcoesBalde,
    pub texto: OpcoesTexto,
    pub onion: OpcoesOnion,
    pub grade: Grade,
    /// O lado de fora da câmera aparece mais claro.
    pub fora_clara: bool,
    /// A timeline e os keyframes grudam no começo dos frames.
    pub ima: bool,
    /// O que se arrasta anda num eixo só.
    pub eixo: bool,
}

impl Default for Preferencias {
    fn default() -> Self {
        Self {
            ferramenta: Ferramenta::Pincel,
            pincel: OpcoesPincel::default(),
            borracha: OpcoesPincel { tamanho: 24.0, pressao_no_tamanho: false, ..Default::default() },
            guardados: Default::default(),
            balde: OpcoesBalde::default(),
            texto: OpcoesTexto::default(),
            onion: OpcoesOnion::default(),
            grade: Grade::default(),
            fora_clara: false,
            ima: true,
            eixo: false,
        }
    }
}

impl Preferencias {
    pub fn carregar(arquivo: Option<&PathBuf>) -> Self {
        arquivo.and_then(|a| std::fs::read(a).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
}

impl Editor {
    pub(super) fn preferencias(&self) -> Preferencias {
        // Laço e Texto não voltam ativos (abrir o projeto direto numa seleção confunde)
        let ferramenta = match self.ferramenta {
            Ferramenta::Laco | Ferramenta::Texto => Ferramenta::Pincel,
            f => f,
        };
        Preferencias {
            ferramenta,
            pincel: self.pincel,
            borracha: self.borracha,
            guardados: self.guardados.clone(),
            balde: self.balde,
            texto: self.texto,
            onion: self.onion,
            grade: self.grade,
            fora_clara: self.cam.fora_clara,
            ima: self.cam.ima,
            eixo: self.eixo.ligado,
        }
    }

    /// Guarda as preferências se mudaram (no máximo uma vez por segundo, ou `agora_ja`).
    pub(super) fn salvar_preferencias(&mut self, agora: f64, agora_ja: bool) {
        let atual = self.preferencias();
        if atual == self.pref_salvas {
            self.pref_salvar_em = None;
            return;
        }
        let quando = *self.pref_salvar_em.get_or_insert(agora + 1.0);
        if !agora_ja && agora < quando {
            return;
        }
        if let (Some(a), Ok(json)) = (&self.pref_arquivo, serde_json::to_vec_pretty(&atual)) {
            if let Err(e) = std::fs::write(a, json) {
                log::warn!("não consegui salvar as preferências: {e}");
            }
        }
        self.pref_salvas = atual;
        self.pref_salvar_em = None;
    }
}
