use std::rc::Rc;

use mlua::prelude::*;

use gauchito_core::lines::last_line;
use gauchito_ui::{Color, CursorShape, Frame, Modifier, Span, Style, atoms};

use super::{LuaBuffer, color, known};
use crate::Host;
use crate::api::Clusters;

pub(crate) struct LuaFrame {
    host: Rc<Host>,
    frame: Frame,
}

impl LuaFrame {
    pub(crate) fn new(host: Rc<Host>) -> LuaResult<LuaFrame> {
        let frame = {
            let screen = host.screen("frame")?;
            let (width, height) = screen.size().map_err(LuaError::external)?;

            Frame::new(width, height)
        };

        Ok(LuaFrame { host, frame })
    }

    fn read_shape(name: &str) -> LuaResult<CursorShape> {
        match name {
            "block" => Ok(CursorShape::Block),
            "bar" => Ok(CursorShape::Bar),
            "underline" => Ok(CursorShape::Underline),
            _ => Err(LuaError::runtime(format!("unknown cursor shape: {name}"))),
        }
    }

    fn read_color(table: &LuaTable, name: &str) -> LuaResult<Option<Color>> {
        let value: LuaValue = table.get(name)?;

        if value.is_nil() {
            return Ok(None);
        }

        if let LuaValue::Integer(n) = value {
            return match u8::try_from(n) {
                Ok(index) => Ok(Some(Color::Indexed(index))),
                Err(_) => Err(LuaError::runtime(format!("{name}: a color index is 0 to 255"))),
            };
        }

        let text = value.to_string()?;

        match color::parse(&text) {
            Some(color) => Ok(Some(color)),
            None => Err(LuaError::runtime(format!("{name}: unknown color {text}"))),
        }
    }

    fn read_modifier(table: &LuaTable, name: &str, modifier: Modifier, style: Style) -> LuaResult<Style> {
        let on: Option<bool> = table.get(name)?;

        match on {
            Some(true) => Ok(style.add_modifier(modifier)),
            Some(false) => Ok(style.remove_modifier(modifier)),
            None => Ok(style),
        }
    }

    fn read_style(table: &LuaTable) -> LuaResult<Style> {
        known(table, "style", &["fg", "bg", "bold", "dim", "italic", "underline", "reverse"])?;

        let mut style = Style::new();

        if let Some(fg) = LuaFrame::read_color(table, "fg")? {
            style = style.fg(fg);
        }

        if let Some(bg) = LuaFrame::read_color(table, "bg")? {
            style = style.bg(bg);
        }

        style = LuaFrame::read_modifier(table, "bold", Modifier::BOLD, style)?;
        style = LuaFrame::read_modifier(table, "dim", Modifier::DIM, style)?;
        style = LuaFrame::read_modifier(table, "italic", Modifier::ITALIC, style)?;
        style = LuaFrame::read_modifier(table, "underline", Modifier::UNDERLINED, style)?;
        style = LuaFrame::read_modifier(table, "reverse", Modifier::REVERSED, style)?;

        Ok(style)
    }

    fn read_spans(table: Option<LuaTable>) -> LuaResult<Vec<Span>> {
        let mut spans = Vec::new();

        let Some(table) = table else {
            return Ok(spans);
        };

        for span in table.sequence_values::<LuaTable>() {
            let span = span?;

            known(&span, "f:line", &["from", "to", "at", "style"])?;

            let at: Option<usize> = span.get("at")?;
            let from: Option<usize> = span.get("from")?;
            let to: Option<usize> = span.get("to")?;
            let style = LuaFrame::read_style(&span.get("style")?)?;

            match (at, from, to) {
                (Some(at), None, None) => spans.push(Span::At(at, style)),
                (None, Some(from), Some(to)) => spans.push(Span::Bytes(from, to, style)),
                _ => return Err(LuaError::runtime("f:line: a span is from and to, or at")),
            }
        }

        Ok(spans)
    }
}

type LineArguments = (u16, u16, LuaUserDataRef<LuaBuffer>, usize, usize, usize, Option<LuaTable>, Option<usize>);

impl LuaUserData for LuaFrame {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("w", |_, this| Ok(this.frame.width()));
        fields.add_field_method_get("h", |_, this| Ok(this.frame.height()));
    }

    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("text", |lua, this, (x, y, text, style): (u16, u16, String, Option<LuaTable>)| {
            let mut drawn = Style::default();

            if let Some(style) = style {
                drawn = LuaFrame::read_style(&style)?;
            }

            this.frame.text(x, y, &atoms(&text, Clusters::of(lua)), drawn);

            Ok(())
        });

        methods.add_method_mut("line", |lua, this, (x, y, buf, n, col, tw, spans, at): LineArguments| {
            let tw = LuaBuffer::tab_width(tw)?;
            let spans = LuaFrame::read_spans(spans)?;
            let buf = buf.0.borrow();

            for span in &spans {
                match *span {
                    Span::At(at, _) => LuaBuffer::range(&buf, at, at, "f:line")?,
                    Span::Bytes(from, to, _) => LuaBuffer::range(&buf, from, to, "f:line")?,
                };
            }

            if let Some(at) = at {
                LuaBuffer::boundary(&buf, at)?;
            }

            if n > last_line(&buf.text().slice(..)) {
                return Ok(None);
            }

            let line = LuaBuffer::laid(lua, &buf, n, tw);

            this.frame.line(x, y, &line, col, &spans);

            Ok(at.and_then(|at| this.frame.landed(x, y, &line, col, at)))
        });

        methods.add_method("region", |_, this, (x, y, w, h): (u16, u16, u16, u16)| {
            let region = this.frame.region(x, y, w, h);

            Ok(LuaFrame { host: this.host.clone(), frame: region })
        });

        methods.add_method_mut("style", |_, this, style: LuaTable| {
            let style = LuaFrame::read_style(&style)?;

            this.frame.style(style);

            Ok(())
        });

        methods.add_method_mut("clear", |_, this, ()| {
            this.frame.clear();

            Ok(())
        });

        methods.add_method_mut("cursor", |_, this, (x, y, name): (u16, u16, String)| {
            let shape = LuaFrame::read_shape(&name)?;

            this.frame.cursor(x, y, shape);

            Ok(())
        });

        methods.add_method("draw", |_, this, ()| {
            let mut screen = this.host.screen.borrow_mut();
            let screen = screen.as_mut().expect("a frame is made only once there is a screen");

            this.frame.draw(screen.as_mut()).map_err(LuaError::external)
        });
    }
}
