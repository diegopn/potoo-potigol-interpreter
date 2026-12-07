use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn random_next(&mut self) -> u64 {
        let mut state = self.random_state;
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        self.random_state = state.max(1);
        state
    }

    pub(in crate::interpreter) fn random_unit(&mut self) -> f64 {
        (self.random_next() >> 11) as f64 / (1_u64 << 53) as f64
    }

    pub(in crate::interpreter) fn random_index(&mut self, length: usize) -> Option<usize> {
        if length == 0 {
            None
        } else {
            Some((self.random_next() as u128 % length as u128) as usize)
        }
    }

    pub(in crate::interpreter) fn random_integer(
        &mut self,
        minimum: i32,
        maximum: i32,
        span: SourceSpan,
    ) -> RuntimeResult<i32> {
        if minimum > maximum {
            return Err(vec![self.error("limite inferior excede a superior", span)]);
        }
        let width = (i64::from(maximum) - i64::from(minimum) + 1) as u128;
        let offset = (self.random_next() as u128 % width) as i128;
        Ok((i128::from(minimum) + offset) as i32)
    }
}
