//! O que uma camada tem a mais: ser uma máscara, e quanto ela acompanha a câmera.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::prender::{inv, mul, M};
use crate::{Camada, Camera, Pose, Projeto};

/// A camada não é pintada: ela diz onde as de baixo aparecem. A cor não importa, só a forma (e a
/// transparência, que deixa a borda macia).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mascara {
    /// Ids das camadas recortadas.
    pub camadas: Vec<u64>,
    /// Mostrar o que está fora da forma, em vez de dentro.
    #[serde(default)]
    pub fora: bool,
}

/// Quanto a camada acompanha a câmera.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Distancia {
    #[default]
    Normal,
    /// Anda só uma parte do que a cena anda: 0 = parada, 1 = igual à cena.
    Longe(f64),
    /// Sempre no mesmo lugar do vídeo.
    Tela,
}

impl Distancia {
    pub fn normal(&self) -> bool {
        matches!(self, Distancia::Normal)
    }

    /// Como a câmera em `k` vê uma camada a esta distância.
    pub fn camera(&self, k: &Pose, tam: [f64; 2]) -> Pose {
        match *self {
            Distancia::Normal => *k,
            Distancia::Tela => Pose { c: [tam[0] / 2.0, tam[1] / 2.0], z: 1.0, r: 0.0 },
            Distancia::Longe(q) => {
                let c = [0, 1].map(|i| tam[i] / 2.0 + (k.c[i] - tam[i] / 2.0) * q);
                Pose { c, z: k.z.powf(q), r: k.r }
            }
        }
    }

    /// Onde pôr a camada na cena inteira, para ela aparecer certa dentro do retângulo da câmera.
    pub fn na_cena(&self, k: &Pose, tam: [f64; 2]) -> Option<M> {
        (!self.normal()).then(|| mul(&inv(&ver(k, tam)).expect("o zoom nunca é zero"), &ver(&self.camera(k, tam), tam)))
    }
}

/// Da cena para o vídeo, como matriz.
pub fn ver(k: &Pose, tam: [f64; 2]) -> M {
    let (o, x, y) = (k.ver([0.0, 0.0], tam), k.ver([1.0, 0.0], tam), k.ver([0.0, 1.0], tam));
    [x[0] - o[0], x[1] - o[1], y[0] - o[0], y[1] - o[1], o[0], o[1]]
}

/// Qual máscara recorta a camada (mesmo escondida).
pub fn mascara_de(camadas: &[Camada], ci: usize) -> Option<usize> {
    let id = camadas.get(ci)?.id;
    (ci + 1..camadas.len()).find(|&m| camadas[m].mascara.as_ref().is_some_and(|x| x.camadas.contains(&id)))
}

impl Projeto {
    /// Vira máscara, recortando a camada logo abaixo; ou volta a ser uma camada comum.
    pub fn usar_como_mascara(&mut self, camada: usize, sim: bool) {
        if self.camadas[camada].background {
            return;
        }
        self.camadas[camada].mascara = sim.then(|| {
            let abaixo = camada.checked_sub(1).map(|i| &self.camadas[i]).filter(|c| c.mascara.is_none());
            Mascara { camadas: abaixo.map(|c| c.id).into_iter().collect(), fora: false }
        });
        self.largar_de_outras(camada);
        self.arrumar_mascaras();
    }

    /// Liga ou desliga o recorte de `alvo` pela máscara `camada`.
    pub fn recortar(&mut self, camada: usize, alvo: usize, sim: bool) {
        let id = self.camadas[alvo].id;
        let Some(m) = &mut self.camadas[camada].mascara else { return };
        m.camadas.retain(|x| *x != id);
        if sim {
            m.camadas.push(id);
        }
        self.largar_de_outras(camada);
        self.arrumar_mascaras();
    }

    /// Uma camada é recortada por uma máscara só: vale a última escolha.
    fn largar_de_outras(&mut self, camada: usize) {
        let ids = self.camadas[camada].mascara.as_ref().map_or_else(Vec::new, |m| m.camadas.clone());
        for (i, c) in self.camadas.iter_mut().enumerate().filter(|(i, _)| *i != camada) {
            let _ = i;
            if let Some(m) = &mut c.mascara {
                m.camadas.retain(|x| !ids.contains(x));
            }
        }
    }

    /// Só recorta quem está embaixo da máscara e não é outra máscara.
    pub(crate) fn arrumar_mascaras(&mut self) {
        let mut pegas = BTreeSet::new();
        for i in 0..self.camadas.len() {
            let Some(mut m) = self.camadas[i].mascara.take() else { continue };
            let pode: BTreeSet<u64> = self.camadas[..i].iter().filter(|c| c.mascara.is_none()).map(|c| c.id).collect();
            m.camadas.retain(|x| pode.contains(x) && pegas.insert(*x));
            self.camadas[i].mascara = Some(m);
        }
        for c in &mut self.camadas {
            if let Distancia::Longe(q) = &mut c.distancia {
                *q = if q.is_finite() { q.clamp(0.0, 1.0) } else { 1.0 };
            }
        }
    }

    /// A câmera que vale para as distâncias das camadas: ligada, e só na cena.
    pub fn camera_das_distancias(&self) -> Option<&Camera> {
        self.camera_ligada().filter(|_| self.camadas.iter().any(|c| !c.distancia.normal()))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::prender::aplicar;

    #[test]
    fn a_cena_e_a_camera_mostram_a_mesma_coisa() {
        let tam = [1920.0, 1080.0];
        let mut s = 7u64;
        let mut n = |a: f64, b: f64| {
            s = s * 16807 % 2147483647;
            a + (b - a) * s as f64 / 2147483647.0
        };
        for _ in 0..500 {
            let k = Pose { c: [n(-2000.0, 5000.0), n(-1000.0, 3000.0)], z: n(0.3, 4.0), r: n(-90.0, 90.0) };
            let p = [n(0.0, 1920.0), n(0.0, 1080.0)];
            for d in [Distancia::Longe(n(0.0, 1.0)), Distancia::Tela] {
                let (u, v) = (k.ver(aplicar(&d.na_cena(&k, tam).unwrap(), p), tam), d.camera(&k, tam).ver(p, tam));
                assert!((u[0] - v[0]).hypot(u[1] - v[1]) < 1e-6);
            }
            // a câmera no lugar padrão: Longe não mexe em nada
            let q = Distancia::Longe(n(0.0, 1.0)).na_cena(&Pose::do_canvas(1920, 1080), tam).unwrap();
            assert!((aplicar(&q, p)[0] - p[0]).hypot(aplicar(&q, p)[1] - p[1]) < 1e-9);
        }
        let padrao = Pose::do_canvas(1920, 1080);
        let anda = |q| Distancia::Longe(q).camera(&Pose { c: [1560.0, 540.0], ..padrao }, tam).ver([0.0, 0.0], tam)[0];
        assert!((anda(0.4) / anda(1.0) - 0.4).abs() < 1e-12);
    }

    #[test]
    fn mascara_so_recorta_quem_esta_embaixo() {
        let mut p = Projeto::novo("t", 8, 8, 12);
        for _ in 0..3 {
            p.nova_camada();
        }
        let ids: Vec<u64> = p.camadas.iter().map(|c| c.id).collect();
        p.usar_como_mascara(2, true);
        assert_eq!((mascara_de(&p.camadas, 1), mascara_de(&p.camadas, 0), mascara_de(&p.camadas, 3)), (Some(2), None, None));
        p.recortar(2, 0, true);
        p.recortar(2, 3, true); // está em cima: não vale
        assert_eq!(p.camadas[2].mascara.as_ref().unwrap().camadas, [ids[1], ids[0]]);
        // outra máscara leva a camada para ela; uma máscara não recorta outra
        p.usar_como_mascara(3, true);
        assert!(p.camadas[3].mascara.as_ref().unwrap().camadas.is_empty());
        p.recortar(3, 0, true);
        assert_eq!((mascara_de(&p.camadas, 0), mascara_de(&p.camadas, 1)), (Some(3), Some(2)));
        // arrastar para cima tira dela; apagar a máscara devolve
        let mut h = crate::Historico::default();
        h.estrutura(&mut p, |p| p.camadas.swap(1, 2));
        assert_eq!(mascara_de(&p.camadas, 2), None);
        h.desfazer(&mut p);
        assert_eq!(mascara_de(&p.camadas, 1), Some(2));
        p.apagar_camada(2);
        assert_eq!(mascara_de(&p.camadas, 1), None);
    }
}
