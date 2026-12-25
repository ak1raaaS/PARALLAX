use super::*;
use tree_sitter::Node;
#[derive(Default, Serialize, Deserialize, Debug)]
pub struct Flow {
    pub name: String,
    pub line: usize,
    pub nodes: Vec<Step>,
    pub edges: Vec<(usize, usize, String)>,
    pub data: Vec<(usize, usize, String)>,
    pub partial: bool,
}
#[derive(Default, Serialize, Deserialize, Debug)]
pub struct Step {
    pub kind: String,
    pub line: usize,
    pub reads: Vec<String>,
    pub writes: Vec<String>,
    pub args: Vec<Vec<String>>,
    pub calls: Vec<String>,
}
#[derive(Clone, Copy, Default)]
struct Context {
    exit: usize,
    raise: usize,
    brk: Option<usize>,
    again: Option<usize>,
}
fn kids(n: Node) -> Vec<Node> {
    let mut c = n.walk();
    n.named_children(&mut c).collect()
}
fn value(n: Node, src: &str) -> String {
    src[n.byte_range()].chars().take(128).collect()
}
fn access(n: Node, src: &str, s: &mut Step, write: bool, depth: usize) {
    if depth > 64 {
        return;
    }
    let field = |k: &str| n.child_by_field_name(k);
    match n.kind() {
        "identifier" | "shorthand_property_identifier" => {
            let v = value(n, src);
            if write {
                s.writes.push(v)
            } else {
                s.reads.push(v)
            }
        }
        "attribute" | "member_expression" | "field_expression" => {
            if let Some(obj) = n.named_child(0) {
                access(obj, src, s, false, depth + 1)
            }
        }
        "assignment"
        | "augmented_assignment"
        | "assignment_expression"
        | "variable_declarator"
        | "let_declaration"
        | "augmented_assignment_expression" => {
            if let Some(left) = field("left")
                .or_else(|| field("name"))
                .or_else(|| field("pattern"))
            {
                access(left, src, s, true, depth + 1);
                if n.kind().starts_with("augmented") {
                    access(left, src, s, false, depth + 1)
                }
            }
            if let Some(right) = field("right").or_else(|| field("value")) {
                access(right, src, s, false, depth + 1)
            }
        }
        "call" | "call_expression" => {
            if let Some(fun) = field("function") {
                let name = if matches!(fun.kind(), "identifier" | "attribute" | "member_expression")
                {
                    value(fun, src)
                } else {
                    "<dynamic>".into()
                };
                s.calls.push(name);
                let mut args = vec![];
                if let Some(list) = field("arguments") {
                    for a in kids(list) {
                        args.push(if a.kind() == "identifier" {
                            value(a, src)
                        } else {
                            "<expr>".into()
                        });
                    }
                }
                s.args.push(args);
            }
            for child in kids(n) {
                access(child, src, s, false, depth + 1)
            }
        }
        "block"
        | "statement_block"
        | "function_definition"
        | "function_declaration"
        | "function_item"
        | "class_definition"
        | "arrow_function"
        | "type_annotation"
        | "comment"
        | "string"
        | "string_literal" => {}
        _ => {
            for child in kids(n) {
                access(child, src, s, write, depth + 1)
            }
        }
    }
}
impl Flow {
    fn step(&mut self, kind: &str, line: usize) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Step {
            kind: kind.into(),
            line,
            ..Default::default()
        });
        id
    }
    fn edge(&mut self, i: usize, j: usize, tag: &str) {
        self.edges.push((i, j, tag.into()))
    }
    fn build(&mut self, n: Node, src: &str, next: usize, ctx: Context, d: usize) -> usize {
        if d > 80 || self.nodes.len() >= 4096 {
            self.partial = true;
            return next;
        }
        let kind = n.kind();
        if matches!(
            kind,
            "block"
                | "statement_block"
                | "else_clause"
                | "except_clause"
                | "catch_clause"
                | "finally_clause"
        ) {
            let mut tail = next;
            for ch in kids(n).into_iter().rev() {
                if !matches!(kind, "except_clause" | "catch_clause")
                    || matches!(ch.kind(), "block" | "statement_block")
                {
                    tail = self.build(ch, src, tail, ctx, d + 1)
                }
            }
            return tail;
        }
        if matches!(kind, "comment" | "line_comment") {
            return next;
        }
        if kind == "expression_statement"
            && let Some(inner) = n.named_child(0)
            && matches!(
                inner.kind(),
                "if_expression"
                    | "for_expression"
                    | "while_expression"
                    | "loop_expression"
                    | "return_expression"
                    | "break_expression"
                    | "continue_expression"
            )
        {
            return self.build(inner, src, next, ctx, d + 1);
        }
        let line = n.start_position().row + 1;
        let i = self.step(kind, line);
        let field = |k: &str| n.child_by_field_name(k);
        match kind {
            "if_statement" | "if_expression" | "elif_clause" => {
                if let Some(test) = field("condition") {
                    access(test, src, &mut self.nodes[i], false, 0)
                }
                let mut no = next;
                for other in kids(n)
                    .into_iter()
                    .rev()
                    .filter(|a| matches!(a.kind(), "else_clause" | "elif_clause"))
                {
                    no = self.build(other, src, no, ctx, d + 1)
                }
                let yes = field("consequence")
                    .map(|v| self.build(v, src, next, ctx, d + 1))
                    .unwrap_or(next);
                self.edge(i, yes, "true");
                self.edge(i, no, "false");
            }
            "while_statement" | "for_statement" | "for_in_statement" | "while_expression"
            | "for_expression" | "loop_expression" => {
                for key in ["condition", "right", "value"] {
                    if let Some(test) = field(key) {
                        access(test, src, &mut self.nodes[i], false, 0)
                    }
                }
                if let Some(left) = field("left").or_else(|| field("pattern")) {
                    access(left, src, &mut self.nodes[i], true, 0)
                }
                let again = field("increment")
                    .map(|v| self.build(v, src, i, ctx, d + 1))
                    .unwrap_or(i);
                let inner = Context {
                    again: Some(again),
                    brk: Some(next),
                    ..ctx
                };
                let body = field("body")
                    .map(|v| self.build(v, src, again, inner, d + 1))
                    .unwrap_or(again);
                self.edge(i, body, "loop");
                if kind != "loop_expression" {
                    let done = field("alternative")
                        .map(|v| self.build(v, src, next, ctx, d + 1))
                        .unwrap_or(next);
                    self.edge(i, done, "done")
                }
                if let Some(init) = field("initializer") {
                    return self.build(init, src, i, ctx, d + 1);
                }
            }
            "try_statement" => {
                let children = kids(n);
                let mut after = next;
                if let Some(&v) = children.iter().find(|c| c.kind() == "finally_clause") {
                    after = self.build(v, src, next, ctx, d + 1);
                    self.partial = true
                }
                let handler = self.step("exception_dispatch", line);
                self.edge(handler, ctx.raise, "uncaught");
                for c in children
                    .into_iter()
                    .filter(|n| matches!(n.kind(), "except_clause" | "catch_clause"))
                {
                    let h = self.build(c, src, after, ctx, d + 1);
                    self.edge(handler, h, "catch")
                }
                let normal = field("alternative")
                    .map(|v| self.build(v, src, after, ctx, d + 1))
                    .unwrap_or(after);
                if let Some(body) = field("body") {
                    let b = self.build(
                        body,
                        src,
                        normal,
                        Context {
                            raise: handler,
                            ..ctx
                        },
                        d + 1,
                    );
                    self.edge(i, b, "try")
                }
            }
            _ => {
                access(n, src, &mut self.nodes[i], false, 0);
                match kind {
                    "return_statement" | "return_expression" => self.edge(i, ctx.exit, "return"),
                    "throw_statement" | "raise_statement" => self.edge(i, ctx.raise, "raise"),
                    "break_statement" | "break_expression" => {
                        self.edge(i, ctx.brk.unwrap_or(next), "break")
                    }
                    "continue_statement" | "continue_expression" => {
                        self.edge(i, ctx.again.unwrap_or(next), "continue")
                    }
                    _ => {
                        if matches!(
                            kind,
                            "switch_statement"
                                | "match_expression"
                                | "with_statement"
                                | "do_statement"
                        ) {
                            self.partial = true
                        }
                        self.edge(
                            i,
                            next,
                            if self.nodes[i].calls.is_empty() {
                                "next"
                            } else {
                                "call → resume"
                            },
                        )
                    }
                }
            }
        }
        if !self.nodes[i].calls.is_empty() {
            self.edge(i, ctx.raise, "may throw")
        }
        i
    }
    fn reaching(&mut self, entry: usize) {
        let mut adj = vec![vec![]; self.nodes.len()];
        for (a, b, _) in &self.edges {
            adj[*a].push(*b)
        }
        let mut alive = HashSet::new();
        let mut todo = vec![entry];
        while let Some(i) = todo.pop() {
            if alive.insert(i) {
                todo.extend(adj[i].iter().copied())
            }
        }
        let mut budget = 100000;
        'defs: for (i, n) in self.nodes.iter().enumerate() {
            if !alive.contains(&i) {
                continue;
            }
            for name in &n.writes {
                let mut seen = HashSet::new();
                let mut q = adj[i].clone();
                while let Some(j) = q.pop() {
                    if budget == 0 {
                        self.partial = true;
                        break 'defs;
                    }
                    budget -= 1;
                    if !seen.insert(j) {
                        continue;
                    }
                    if self.nodes[j].reads.contains(name) {
                        self.data.push((i, j, name.clone()))
                    }
                    if !self.nodes[j].writes.contains(name) {
                        q.extend(adj[j].iter().copied())
                    }
                }
            }
        }
    }
}
use std::collections::HashSet;
pub fn function(n: Node, src: &str, name: &str) -> Option<Flow> {
    let body = n.child_by_field_name("body")?;
    let line = n.start_position().row + 1;
    let mut f = Flow {
        name: name.into(),
        line,
        ..Default::default()
    };
    let entry = f.step("entry", line);
    let exit = f.step("exit", n.end_position().row + 1);
    let raise = f.step("exception", line);
    if let Some(args) = n.child_by_field_name("parameters") {
        for a in kids(args) {
            let key = a
                .child_by_field_name("pattern")
                .or_else(|| a.child_by_field_name("name"))
                .or_else(|| a.named_child(0))
                .unwrap_or(a);
            if key.kind() == "identifier" {
                f.nodes[entry].writes.push(value(key, src))
            } else {
                f.partial = true
            }
        }
    }
    let start = f.build(
        body,
        src,
        exit,
        Context {
            exit,
            raise,
            ..Default::default()
        },
        0,
    );
    f.edge(entry, start, "enter");
    f.reaching(entry);
    Some(f)
}
