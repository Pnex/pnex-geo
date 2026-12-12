//! The forward pass of the model in plain Rust, for one text: the same scores as `Model::forward`, without the
//! cost of the candle operations (about 0.5 ms for one text).

use super::{DIM, HEADS, LABELS, LAYERS};
use candle_core::{Device, Result, Tensor};
use std::collections::HashMap;

/// `y = x W^T + b`, W: (out, in).
struct Linear {
    w: Vec<f32>,
    b: Vec<f32>,
    out: usize,
}

impl Linear {
    fn apply(&self, x: &[f32]) -> Vec<f32> {
        let n = x.len();
        (0..self.out)
            .map(|o| {
                self.b[o]
                    + self.w[o * n..(o + 1) * n]
                        .iter()
                        .zip(x)
                        .map(|(a, b)| a * b)
                        .sum::<f32>()
            })
            .collect()
    }
}

struct Norm {
    w: Vec<f32>,
    b: Vec<f32>,
}

impl Norm {
    fn apply(&self, x: &[f32]) -> Vec<f32> {
        let n = x.len() as f32;
        let mean = x.iter().sum::<f32>() / n;
        let var = x.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n;
        let d = (var + 1e-5).sqrt();
        x.iter()
            .zip(&self.w)
            .zip(&self.b)
            .map(|((v, w), b)| (v - mean) / d * w + b)
            .collect()
    }
}

struct Layer {
    ln1: Norm,
    qkv: Linear,
    o: Linear,
    ln2: Norm,
    ff1: Linear,
    ff2: Linear,
}

pub struct Weights {
    parts: Vec<f32>,
    position: Vec<f32>,
    layers: Vec<Layer>,
    ln: Norm,
    out: Linear,
}

/// The `gelu` of candle: the tanh form.
fn gelu(x: f32) -> f32 {
    0.5 * x * (1.0 + ((2.0 / std::f32::consts::PI).sqrt() * (x + 0.044715 * x * x * x)).tanh())
}

impl Weights {
    pub fn load(path: &std::path::Path) -> Result<Self> {
        let t: HashMap<String, Tensor> = candle_core::safetensors::load(path, &Device::Cpu)?;
        let v = |k: &str| -> Result<Vec<f32>> {
            t.get(k)
                .ok_or_else(|| candle_core::Error::Msg(format!("no {k}")))?
                .flatten_all()?
                .to_vec1()
        };
        let lin = |k: &str, out: usize| -> Result<Linear> {
            Ok(Linear {
                w: v(&format!("{k}.weight"))?,
                b: v(&format!("{k}.bias"))?,
                out,
            })
        };
        let norm = |k: &str| -> Result<Norm> {
            Ok(Norm {
                w: v(&format!("{k}.weight"))?,
                b: v(&format!("{k}.bias"))?,
            })
        };
        let layers = (0..LAYERS)
            .map(|i| {
                let p = format!("layer{i}");
                Ok(Layer {
                    ln1: norm(&format!("{p}.ln1"))?,
                    qkv: lin(&format!("{p}.qkv"), 3 * DIM)?,
                    o: lin(&format!("{p}.o"), DIM)?,
                    ln2: norm(&format!("{p}.ln2"))?,
                    ff1: lin(&format!("{p}.ff1"), 2 * DIM)?,
                    ff2: lin(&format!("{p}.ff2"), DIM)?,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Weights {
            parts: v("parts.weight")?,
            position: v("position.weight")?,
            layers,
            ln: norm("ln")?,
            out: lin("out", LABELS.len())?,
        })
    }

    /// The scores of the labels for each word. `parts`: the output of `features`.
    pub fn scores(&self, parts: &[Vec<u32>]) -> Vec<Vec<f32>> {
        let l = parts.len();
        let mut x: Vec<Vec<f32>> = parts
            .iter()
            .enumerate()
            .map(|(j, ids)| {
                let mut v = self.position[j * DIM..(j + 1) * DIM].to_vec();
                for &id in ids {
                    let e = &self.parts[id as usize * DIM..(id as usize + 1) * DIM];
                    v.iter_mut().zip(e).for_each(|(a, b)| *a += b);
                }
                v
            })
            .collect();
        let dh = DIM / HEADS;
        let scale = 1.0 / (dh as f32).sqrt();
        for layer in &self.layers {
            let qkv: Vec<Vec<f32>> = x
                .iter()
                .map(|v| layer.qkv.apply(&layer.ln1.apply(v)))
                .collect();
            for i in 0..l {
                let mut a = vec![0f32; DIM];
                for h in 0..HEADS {
                    let q = &qkv[i][h * dh..(h + 1) * dh];
                    let s: Vec<f32> = (0..l)
                        .map(|j| {
                            q.iter()
                                .zip(&qkv[j][DIM + h * dh..DIM + (h + 1) * dh])
                                .map(|(a, b)| a * b)
                                .sum::<f32>()
                                * scale
                        })
                        .collect();
                    let m = s.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
                    let e: Vec<f32> = s.iter().map(|v| (v - m).exp()).collect();
                    let z: f32 = e.iter().sum();
                    for (j, w) in e.iter().enumerate() {
                        let vj = &qkv[j][2 * DIM + h * dh..2 * DIM + (h + 1) * dh];
                        a[h * dh..(h + 1) * dh]
                            .iter_mut()
                            .zip(vj)
                            .for_each(|(o, v)| *o += w / z * v);
                    }
                }
                let o = layer.o.apply(&a);
                x[i].iter_mut().zip(o).for_each(|(v, o)| *v += o);
            }
            for v in x.iter_mut() {
                let f: Vec<f32> = layer
                    .ff1
                    .apply(&layer.ln2.apply(v))
                    .into_iter()
                    .map(gelu)
                    .collect();
                v.iter_mut()
                    .zip(layer.ff2.apply(&f))
                    .for_each(|(a, b)| *a += b);
            }
        }
        x.iter()
            .map(|v| self.out.apply(&self.ln.apply(v)))
            .collect()
    }
}
