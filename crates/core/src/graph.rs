//! Gráficos livianos: convierte una serie del historial en los comandos de un `Path` de la
//! interfaz (equivalente a un SVG simple). Sin dependencias y sin asignar si el búfer ya tiene
//! capacidad.

use std::fmt::Write as _;

use crate::HISTORY_LEN;

/// Ancho y alto del espacio de dibujo (`viewbox` del `Path`).
pub const VIEW_W: f32 = HISTORY_LEN as f32;
pub const VIEW_H: f32 = 100.0;

/// Menor valor de la forma 1, 2 o 5 × 10^k que no es menor que `v`. Da ejes estables al
/// autoescalar: el techo no cambia con cada muestra.
pub fn nice_max(v: f32) -> f32 {
    if !v.is_finite() || v <= 0.0 {
        return 1.0;
    }
    let mag = 10f32.powf(v.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|m| m * mag)
        .find(|c| *c >= v * 0.999)
        .unwrap_or(10.0 * mag)
}

/// Máximo finito de la serie.
pub fn series_max(values: impl Iterator<Item = f32>) -> Option<f32> {
    values
        .filter(|v| v.is_finite())
        .fold(None, |m, v| Some(m.map_or(v, |m: f32| m.max(v))))
}

/// Escribe en `out` los comandos del `Path` para una serie de `len` valores (del más antiguo al más
/// reciente), con `0` abajo y `max` arriba. El último valor queda pegado al borde derecho.
/// Un valor N/D (`NaN`) corta la línea: no se dibuja un valor inventado.
pub fn write_path(out: &mut String, len: usize, values: impl Iterator<Item = f32>, max: f32) {
    out.clear();
    let n = len.min(HISTORY_LEN);
    let skip = len - n;
    let max = if max > 0.0 { max } else { 1.0 };
    let mut pen_down = false;
    for (i, v) in values.skip(skip).enumerate() {
        if !v.is_finite() {
            pen_down = false;
            continue;
        }
        let x = (HISTORY_LEN - n + i) as f32 + 0.5;
        let y = VIEW_H - (v / max).clamp(0.0, 1.0) * VIEW_H;
        let cmd = if pen_down { 'L' } else { 'M' };
        // Un segmento aislado (un solo punto) se dibuja como un trazo mínimo.
        let _ = write!(out, "{cmd} {x:.1} {y:.1} ");
        if !pen_down {
            let _ = write!(out, "L {:.1} {y:.1} ", x + 0.01);
        }
        pen_down = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_ceilings() {
        assert_eq!(nice_max(0.0), 1.0);
        assert_eq!(nice_max(f32::NAN), 1.0);
        assert_eq!(nice_max(0.7), 1.0);
        assert_eq!(nice_max(1.2), 2.0);
        assert_eq!(nice_max(23.0), 50.0);
        assert_eq!(nice_max(50.0), 50.0);
        assert_eq!(nice_max(51.0), 100.0);
        assert_eq!(nice_max(1500.0), 2000.0);
    }

    #[test]
    fn newest_value_is_at_the_right_edge() {
        let mut s = String::new();
        write_path(&mut s, 2, [0.0f32, 100.0].into_iter(), 100.0);
        // Dos puntos: los dos últimos huecos de 300; el valor máximo queda arriba (y = 0).
        assert!(s.contains("M 298.5 100.0"), "{s}");
        assert!(s.contains("299.5 0.0"), "{s}");
    }

    #[test]
    fn nd_breaks_the_line() {
        let mut s = String::new();
        write_path(
            &mut s,
            4,
            [10.0f32, f32::NAN, 20.0, 30.0].into_iter(),
            100.0,
        );
        assert_eq!(s.matches('M').count(), 2, "{s}");
    }

    #[test]
    fn values_are_clamped_and_empty_is_empty() {
        let mut s = String::new();
        write_path(&mut s, 1, [500.0f32].into_iter(), 100.0);
        assert!(s.contains(" 0.0"), "{s}");
        write_path(&mut s, 0, std::iter::empty(), 100.0);
        assert!(s.is_empty());
        write_path(&mut s, 2, [f32::NAN, f32::NAN].into_iter(), 100.0);
        assert!(s.is_empty());
    }

    #[test]
    fn longer_than_history_is_trimmed() {
        let mut s = String::new();
        let v: Vec<f32> = (0..HISTORY_LEN + 50).map(|i| i as f32).collect();
        write_path(&mut s, v.len(), v.iter().copied(), 400.0);
        assert!(s.starts_with("M 0.5 "), "{s}");
        assert_eq!(s.matches('L').count(), HISTORY_LEN);
    }

    #[test]
    fn series_max_ignores_nan() {
        assert_eq!(series_max([1.0f32, f32::NAN, 7.0].into_iter()), Some(7.0));
        assert_eq!(series_max([f32::NAN].into_iter()), None);
    }
}
