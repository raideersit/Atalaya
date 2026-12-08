//! Gráficos livianos: convierte una serie del historial en los comandos de un `Path` de la
//! interfaz (equivalente a un SVG simple). Sin dependencias y sin asignar si el búfer ya tiene
//! capacidad.

use crate::HISTORY_LEN;

/// Espacio de dibujo (`viewbox` del `Path`): un punto por muestra en x (con un margen de 1 a cada
/// lado) y 1000 niveles en y, es decir, 0,1 px de resolución en una gráfica de 100 px. Todo son
/// enteros: formatear números decimales era lo más caro de preparar un gráfico.
pub const VIEW_W: u32 = HISTORY_LEN as u32 + 1;
pub const VIEW_H: u32 = 1000;
/// Margen vertical para que el trazo no se corte en los bordes.
const MARGIN: f32 = 10.0;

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

fn push_u32(out: &mut String, mut v: u32) {
    let mut buf = [0u8; 10];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    // Solo hay dígitos ASCII.
    out.push_str(std::str::from_utf8(&buf[i..]).unwrap_or("0"));
}

/// Escribe en `out` los comandos del `Path` para una serie de `len` valores (del más antiguo al
/// más reciente), con `0` abajo y `max` arriba. El último valor queda pegado al borde derecho.
/// Un valor N/D (`NaN`) corta la línea: no se dibuja un valor inventado.
///
/// Formato: `M x y x y x y …` (tras la `M`, SVG toma cada par siguiente como `L` implícito), con
/// coordenadas enteras dentro de `VIEW_W` × `VIEW_H`.
pub fn write_path(out: &mut String, len: usize, values: impl Iterator<Item = f32>, max: f32) {
    out.clear();
    let n = len.min(HISTORY_LEN);
    let skip = len - n;
    let max = if max > 0.0 { max } else { 1.0 };
    let span = VIEW_H as f32 - 2.0 * MARGIN;
    let mut pen_down = false;
    let mut last_y = 0;
    for (i, v) in values.skip(skip).enumerate() {
        if !v.is_finite() {
            finish_dot(out, pen_down, last_y);
            pen_down = false;
            continue;
        }
        let x = (HISTORY_LEN - n + i + 1) as u32;
        let y = (VIEW_H as f32 - MARGIN - (v / max).clamp(0.0, 1.0) * span).round() as u32;
        if !pen_down {
            out.push_str("M ");
        }
        push_u32(out, x);
        out.push(' ');
        push_u32(out, y);
        out.push(' ');
        pen_down = true;
        last_y = y;
    }
    finish_dot(out, pen_down, last_y);
}

/// Un tramo de un solo punto no dibuja nada con un cap plano: se alarga una unidad hacia la
/// derecha. `x` ya se escribió, así que se recupera del final del texto.
fn finish_dot(out: &mut String, pen_down: bool, last_y: u32) {
    if !pen_down {
        return;
    }
    let tail = out.trim_end();
    let seg_start = tail.rfind('M').unwrap_or(0);
    // Un solo punto en el tramo: "M x y" → tres campos.
    if tail[seg_start..].split_ascii_whitespace().count() == 3 {
        let x: u32 = tail[seg_start..]
            .split_ascii_whitespace()
            .nth(1)
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        push_u32(out, x + 1);
        out.push(' ');
        push_u32(out, last_y);
        out.push(' ');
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

    fn tokens(s: &str) -> Vec<&str> {
        s.split_ascii_whitespace().collect()
    }

    #[test]
    fn newest_value_is_at_the_right_edge() {
        let mut s = String::new();
        write_path(&mut s, 2, [0.0f32, 100.0].into_iter(), 100.0);
        // Dos puntos en las dos últimas columnas; 0 abajo (y = 990) y el máximo arriba (y = 10).
        assert_eq!(s, "M 299 990 300 10 ");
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
        // El punto aislado antes del hueco se alarga una unidad para que se vea.
        assert_eq!(s, "M 297 892 298 892 M 299 794 300 696 ");
    }

    #[test]
    fn single_point_is_visible() {
        let mut s = String::new();
        write_path(&mut s, 1, [50.0f32].into_iter(), 100.0);
        assert_eq!(s, "M 300 500 301 500 ");
    }

    #[test]
    fn values_are_clamped_and_empty_is_empty() {
        let mut s = String::new();
        write_path(&mut s, 2, [500.0f32, -5.0].into_iter(), 100.0);
        assert_eq!(s, "M 299 10 300 990 ");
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
        let t = tokens(&s);
        assert_eq!(t[0], "M");
        assert_eq!(t[1], "1", "empieza en la primera columna");
        assert_eq!((t.len() - 1) / 2, HISTORY_LEN);
        assert_eq!(t[t.len() - 2], "300");
    }

    #[test]
    fn stays_inside_the_view_box() {
        let mut s = String::new();
        let v: Vec<f32> = (0..HISTORY_LEN).map(|i| (i % 7) as f32 * 20.0).collect();
        write_path(&mut s, v.len(), v.iter().copied(), 100.0);
        for pair in tokens(&s)
            .iter()
            .filter(|t| **t != "M")
            .collect::<Vec<_>>()
            .chunks(2)
        {
            let (x, y): (u32, u32) = (pair[0].parse().unwrap(), pair[1].parse().unwrap());
            assert!((1..=VIEW_W).contains(&x) && y <= VIEW_H, "{x} {y}");
        }
    }

    #[test]
    fn series_max_ignores_nan() {
        assert_eq!(series_max([1.0f32, f32::NAN, 7.0].into_iter()), Some(7.0));
        assert_eq!(series_max([f32::NAN].into_iter()), None);
    }
}
