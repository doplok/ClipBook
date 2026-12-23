//! Movimento de folhear: a fita segue o dedo, continua com um peteleco, freia e
//! gruda num ponto. Usado pela tira de frames e pela timeline por camadas.

/// Freio do deslize (por segundo): nem para de repente, nem corre longe.
const FREIO: f32 = 3.2;
/// Abaixo desta velocidade (px/s) a fita para e gruda no frame.
const VEL_MINIMA: f32 = 40.0;

#[derive(Default)]
pub(super) struct Deslize {
    /// Posição (na fita) que está embaixo do triângulo.
    pub desloc: f32,
    pub vel: f32,
    /// Para onde a fita está deslizando sozinha (toque num frame, ímã).
    pub alvo: Option<f32>,
    pub arrastando: bool,
    /// Últimas posições do arrasto (hora, desloc), para a velocidade do peteleco.
    rastro: Vec<(f64, f32)>,
    /// Última posição x do dedo no arrasto (conta também o trecho antes de o arrasto
    /// ser reconhecido e o do quadro em que o dedo solta).
    dedo_x: f32,
}

impl Deslize {
    pub fn em_movimento(&self) -> bool {
        self.arrastando || self.vel != 0.0
    }

    pub fn parar(&mut self) {
        self.vel = 0.0;
        self.alvo = None;
    }

    pub fn comecar(&mut self, agora: f64, x: f32) {
        self.arrastando = true;
        self.alvo = None;
        self.vel = 0.0;
        self.rastro.clear();
        self.rastro.push((agora, self.desloc));
        self.dedo_x = x;
    }

    pub fn mover(&mut self, agora: f64, x: Option<f32>, min: f32, max: f32) {
        let x = x.unwrap_or(self.dedo_x);
        let dx = x - self.dedo_x;
        self.dedo_x = x;
        self.desloc = (self.desloc - dx).clamp(min, max.max(min));
        self.rastro.push((agora, self.desloc));
        // guarda ~0,12 s de rastro, mas sempre as duas últimas posições (celular lento)
        while self.rastro.len() > 2 && agora - self.rastro[0].0 > 0.12 {
            self.rastro.remove(0);
        }
    }

    pub fn soltar(&mut self, dt: f32) {
        self.arrastando = false;
        // velocidade pelo caminho dos últimos ~0,1 s (dedo parado antes de soltar = sem peteleco)
        self.vel = match (self.rastro.first(), self.rastro.last()) {
            // andar e soltar no mesmo quadro: conta pelo menos a duração de um quadro
            (Some(&(t0, x0)), Some(&(t1, x1))) if t1 - t0 < 0.5 => ((x1 - x0) / ((t1 - t0) as f32).max(dt)).clamp(-4000.0, 4000.0),
            _ => 0.0,
        };
        if self.vel.abs() < VEL_MINIMA * 3.0 {
            self.vel = 0.0;
        }
    }

    /// Um quadro do peteleco. Devolve `true` quando ele acaba (hora de grudar no frame).
    pub fn frear(&mut self, dt: f32, min: f32, max: f32) -> bool {
        self.desloc += self.vel * dt;
        self.vel *= (-FREIO * dt).exp();
        if self.desloc < min || self.desloc > max {
            self.desloc = self.desloc.clamp(min, max.max(min));
            self.vel = 0.0;
        }
        if self.vel.abs() < VEL_MINIMA {
            self.vel = 0.0;
            return true;
        }
        false
    }

    /// Desliza um pouco na direção do alvo.
    pub fn seguir_alvo(&mut self, dt: f32) {
        if let Some(a) = self.alvo {
            self.desloc += (a - self.desloc) * (dt * 14.0).min(1.0);
            if (a - self.desloc).abs() < 0.5 {
                self.desloc = a;
                self.alvo = None;
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn peteleco_anda_freia_e_para() {
        let mut d = Deslize::default();
        d.comecar(0.0, 300.0);
        for k in 1..=6 {
            d.mover(k as f64 * 0.016, Some(300.0 - k as f32 * 15.0), 0.0, 5000.0);
        }
        assert_eq!(d.desloc, 90.0, "a fita segue o dedo");
        d.soltar(0.016);
        assert!(d.vel > 500.0);
        let mut quadros = 0;
        while !d.frear(0.016, 0.0, 5000.0) {
            quadros += 1;
            assert!(quadros < 400, "tem que parar");
        }
        assert!(d.desloc > 250.0 && d.desloc < 600.0, "{}", d.desloc);
    }

    #[test]
    fn dedo_parado_antes_de_soltar_nao_da_peteleco() {
        let mut d = Deslize::default();
        d.comecar(0.0, 300.0);
        d.mover(0.02, Some(200.0), 0.0, 5000.0);
        for k in 0..20 {
            d.mover(0.1 + k as f64 * 0.016, Some(200.0), 0.0, 5000.0);
        }
        d.soltar(0.016);
        assert_eq!(d.vel, 0.0);
    }
}
