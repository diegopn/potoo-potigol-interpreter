use super::*;

impl Parser {
    pub(super) fn current_binary_operator(&self) -> Option<(String, u8, bool)> {
        let (operator, precedence, right_associative) = match &self.current().kind {
            TokenKind::Operator(operator) => match operator.as_str() {
                "==" | "<>" | "<" | "<=" | ">" | ">=" => (operator.as_str(), 3, false),
                "::" => (operator.as_str(), 7, true),
                "+" | "-" => (operator.as_str(), 5, false),
                "*" | "/" => (operator.as_str(), 6, false),
                "^" => (operator.as_str(), 8, true),
                _ => return None,
            },
            TokenKind::Identifier(word) => match word.as_str() {
                "ou" => (word.as_str(), 1, false),
                "e" => (word.as_str(), 2, false),
                "mod" | "div" => (word.as_str(), 6, false),
                "formato" => (word.as_str(), 4, false),
                _ => return None,
            },
            _ => return None,
        };
        Some((operator.to_owned(), precedence, right_associative))
    }

    pub(super) fn looks_like_function_declaration(&self) -> bool {
        self.looks_like_function_declaration_at(self.index)
    }

    pub(super) fn looks_like_function_declaration_at(&self, start: usize) -> bool {
        let Some(mut index) = self.function_signature_end(start) else {
            return false;
        };
        while matches!(
            self.tokens.get(index).map(|token| &token.kind),
            Some(TokenKind::Newline)
        ) {
            index += 1;
        }
        if self.token_at(index, |kind| matches!(kind, TokenKind::Symbol(':'))) {
            return true;
        }
        if self.token_at(
            index,
            |kind| matches!(kind, TokenKind::Operator(operator) if operator == "="),
        ) {
            return true;
        }
        if self.token_at(index, |kind| {
            matches!(kind, TokenKind::Identifier(word) if matches!(word.as_str(), "fim" | "caso" | "senão" | "senao"))
        }) {
            return false;
        }
        if self.token_at(index, |kind| matches!(kind, TokenKind::Identifier(_)))
            || self.token_at(index, |kind| {
                matches!(
                    kind,
                    TokenKind::Integer(_)
                        | TokenKind::Real(_)
                        | TokenKind::String(_)
                        | TokenKind::Character(_)
                        | TokenKind::Symbol('(' | '[')
                )
            })
        {
            return self.tokens[index..]
                .iter()
                .any(|token| matches!(&token.kind, TokenKind::Identifier(word) if word == "fim"));
        }
        false
    }

    pub(super) fn looks_like_empty_function_body_declaration(&self) -> bool {
        self.looks_like_empty_function_body_declaration_at(self.index)
    }

    pub(super) fn looks_like_empty_function_body_declaration_at(&self, start: usize) -> bool {
        let Some(mut index) = self.function_signature_end(start) else {
            return false;
        };
        while matches!(
            self.tokens.get(index).map(|token| &token.kind),
            Some(TokenKind::Newline)
        ) {
            index += 1;
        }
        self.token_at(
            index,
            |kind| matches!(kind, TokenKind::Identifier(word) if word == "fim"),
        ) && (self.depth == 1
            || self.tokens[index + 1..]
                .iter()
                .any(|token| matches!(&token.kind, TokenKind::Identifier(word) if word == "fim")))
    }

    pub(super) fn function_signature_end(&self, start: usize) -> Option<usize> {
        if !self.token_at(start, |kind| matches!(kind, TokenKind::Identifier(_))) {
            return None;
        }
        let mut index = start + 1;
        while matches!(
            self.tokens.get(index).map(|token| &token.kind),
            Some(TokenKind::Newline)
        ) {
            index += 1;
        }
        if !self.token_at(index, |kind| matches!(kind, TokenKind::Symbol('('))) {
            return None;
        }
        index += 1;
        let mut nesting = 1usize;
        while index < self.tokens.len() && nesting > 0 {
            match self.tokens[index].kind {
                TokenKind::Symbol('(') => nesting += 1,
                TokenKind::Symbol(')') => nesting -= 1,
                TokenKind::Eof => return None,
                _ => {}
            }
            index += 1;
        }
        (nesting == 0).then_some(index)
    }

    pub(super) fn looks_like_immutable_binding(&self) -> bool {
        if let TokenKind::Identifier(word) = &self.current().kind
            && is_reserved_keyword(word)
        {
            return false;
        }
        let mut index = self.index;
        let mut nesting = 0usize;
        loop {
            let Some(token) = self.tokens.get(index) else {
                return false;
            };
            match &token.kind {
                TokenKind::Symbol('(' | '[') => nesting += 1,
                TokenKind::Symbol(')' | ']') => {
                    if nesting == 0 {
                        return false;
                    }
                    nesting -= 1;
                }
                TokenKind::Operator(operator) if nesting == 0 && operator == "=" => {
                    return true;
                }
                TokenKind::Newline | TokenKind::Eof if nesting == 0 => return false,
                TokenKind::Eof => return false,
                _ => {}
            }
            index += 1;
        }
    }

    pub(super) fn looks_like_lambda_parameters(&self) -> bool {
        let mut index = self.index;
        let mut nesting = 1usize;
        while let Some(token) = self.tokens.get(index) {
            match token.kind {
                TokenKind::Symbol('(') => nesting += 1,
                TokenKind::Symbol(')') => {
                    nesting = nesting.saturating_sub(1);
                    if nesting == 0 {
                        let mut arrow = index + 1;
                        while self.token_at(arrow, |kind| matches!(kind, TokenKind::Newline)) {
                            arrow += 1;
                        }
                        return self.token_at(arrow, |kind| {
                            matches!(kind, TokenKind::Operator(operator) if operator == "=>")
                        });
                    }
                }
                TokenKind::Eof => return false,
                _ => {}
            }
            index += 1;
        }
        false
    }

    pub(super) fn starts_type_member(&self) -> bool {
        self.starts_type_member_at(self.index)
    }

    pub(super) fn starts_type_member_at(&self, mut index: usize) -> bool {
        while matches!(
            self.tokens.get(index).map(|token| &token.kind),
            Some(TokenKind::Newline)
        ) {
            index += 1;
        }
        if self.token_at(
            index,
            |kind| matches!(kind, TokenKind::Identifier(word) if word == "fim"),
        ) {
            return true;
        }
        if self.token_at(index, |kind| {
            matches!(kind, TokenKind::Identifier(word) if matches!(word.as_str(), "def" | "val" | "var"))
        }) {
            index += 1;
        }
        if !self.token_at(index, |kind| matches!(kind, TokenKind::Identifier(_))) {
            return false;
        }
        index += 1;
        loop {
            while matches!(
                self.tokens.get(index).map(|token| &token.kind),
                Some(TokenKind::Newline)
            ) {
                index += 1;
            }
            if !self.token_at(index, |kind| matches!(kind, TokenKind::Symbol(','))) {
                break;
            }
            index += 1;
            while matches!(
                self.tokens.get(index).map(|token| &token.kind),
                Some(TokenKind::Newline)
            ) {
                index += 1;
            }
            if !self.token_at(index, |kind| matches!(kind, TokenKind::Identifier(_))) {
                return false;
            }
            index += 1;
        }
        if self.token_at(index, |kind| matches!(kind, TokenKind::Symbol(':'))) {
            return true;
        }
        if self.token_at(index, |kind| {
            matches!(kind, TokenKind::Operator(operator) if matches!(operator.as_str(), "=" | ":="))
        }) {
            return true;
        }
        self.looks_like_function_declaration_at(index)
            || self.looks_like_empty_function_body_declaration_at(index)
    }
}
