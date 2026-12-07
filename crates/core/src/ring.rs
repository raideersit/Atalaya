/// Búfer circular de tamaño fijo, sin asignaciones tras crearlo.
///
/// El historial de PerfDash vive solo en memoria (ver `docs/ARQUITECTURA.md` §4.3).
#[derive(Debug, Clone)]
pub struct RingBuffer<T: Copy + Default, const N: usize> {
    buf: [T; N],
    head: usize,
    len: usize,
}

impl<T: Copy + Default, const N: usize> RingBuffer<T, N> {
    pub fn new() -> Self {
        assert!(N > 0, "la capacidad debe ser mayor que cero");
        Self {
            buf: [T::default(); N],
            head: 0,
            len: 0,
        }
    }

    pub fn push(&mut self, value: T) {
        self.buf[self.head] = value;
        self.head = (self.head + 1) % N;
        if self.len < N {
            self.len += 1;
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub const fn capacity(&self) -> usize {
        N
    }

    /// Último valor insertado.
    pub fn latest(&self) -> Option<T> {
        if self.len == 0 {
            None
        } else {
            Some(self.buf[(self.head + N - 1) % N])
        }
    }

    /// Itera del valor más antiguo al más reciente.
    pub fn iter(&self) -> impl Iterator<Item = T> + '_ {
        let start = (self.head + N - self.len) % N;
        (0..self.len).map(move |i| self.buf[(start + i) % N])
    }
}

impl<T: Copy + Default, const N: usize> Default for RingBuffer<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_buffer() {
        let r: RingBuffer<f32, 4> = RingBuffer::new();
        assert!(r.is_empty());
        assert_eq!(r.latest(), None);
        assert_eq!(r.iter().count(), 0);
    }

    #[test]
    fn keeps_order_before_wrap() {
        let mut r: RingBuffer<u32, 4> = RingBuffer::new();
        r.push(1);
        r.push(2);
        r.push(3);
        assert_eq!(r.iter().collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!(r.latest(), Some(3));
    }

    #[test]
    fn overwrites_oldest_after_wrap() {
        let mut r: RingBuffer<u32, 3> = RingBuffer::new();
        for v in 1..=5 {
            r.push(v);
        }
        assert_eq!(r.len(), 3);
        assert_eq!(r.capacity(), 3);
        assert_eq!(r.iter().collect::<Vec<_>>(), vec![3, 4, 5]);
        assert_eq!(r.latest(), Some(5));
    }
}
