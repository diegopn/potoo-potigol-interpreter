use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn bigint_operation(
        &mut self,
        left: &str,
        right: &str,
        operation: char,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let left_digits = left.len() as u64;
        let right_digits = right.len() as u64;
        let work = if matches!(operation, '*' | '/' | '%') {
            left_digits.saturating_mul(right_digits)
        } else {
            left_digits.saturating_add(right_digits)
        };
        self.consume_work(work.max(1), span)?;
        let result = match operation {
            '+' => crate::bigint::add(left, right),
            '-' => crate::bigint::subtract(left, right),
            '*' => crate::bigint::multiply(left, right),
            '/' | '%' => {
                let (quotient, remainder) = crate::bigint::div_rem(left, right)
                    .ok_or_else(|| vec![self.error("divisão por zero", span)])?;
                if operation == '/' {
                    quotient
                } else {
                    remainder
                }
            }
            _ => return Err(vec![self.error("operação BigInt desconhecida", span)]),
        };
        self.check_string_size(result.len(), span)?;
        Ok(Value::BigInteger(result))
    }

    pub(in crate::interpreter) fn bigint_power(
        &mut self,
        base: &str,
        exponent: u64,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let mut result = String::from("1");
        let mut base = base.to_owned();
        let mut exponent = exponent;
        while exponent > 0 {
            if exponent & 1 == 1 {
                result = match self.bigint_operation(&result, &base, '*', span)? {
                    Value::BigInteger(result) => result,
                    _ => unreachable!(),
                };
            }
            exponent >>= 1;
            if exponent > 0 {
                base = match self.bigint_operation(&base, &base, '*', span)? {
                    Value::BigInteger(base) => base,
                    _ => unreachable!(),
                };
            }
        }
        Ok(Value::BigInteger(result))
    }
}
