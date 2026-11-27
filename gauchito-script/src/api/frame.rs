use std::rc::Rc;

use mlua::prelude::*;

use gauchito_ui::{Color, CursorShape, Frame, Modifier, Style};

use crate::Host;
use crate::api::buf::LuaBuffer;
use crate::api::tab_width;

// A frame of the screen, or a region of one, for Lua: the arguments are read here and the drawing is
// the canvas's.
struct LuaFrame {
    host: Rc<Host>,
    frame: Frame,
}

pub(super) fn function(lua: &Lua, host: Rc<Host>) -> LuaResult<LuaFunction> {
    lua.create_function(move |_, ()| LuaFrame::new(host.clone()))
}

impl LuaFrame {
    fn new(host: Rc<Host>) -> LuaResult<Self> {
        let frame = {
            let screen = host.screen("frame")?;
            let (width, height) = screen.size().map_err(LuaError::external)?;

            Frame::new(width, height, screen.clusters())
        };

        Ok(LuaFrame { host, frame })
    }
}

fn shape(name: &str) -> LuaResult<CursorShape> {
    match name {
        "block" => Ok(CursorShape::Block),
        "bar" => Ok(CursorShape::Bar),
        "underline" => Ok(CursorShape::Underline),
        other => Err(LuaError::runtime(format!("unknown cursor shape: {other}"))),
    }
}

fn spans(table: Option<LuaTable>) -> LuaResult<Vec<(usize, usize, Style)>> {
    let Some(table) = table else {
        return Ok(Vec::new());
    };
    table
        .sequence_values::<LuaTable>()
        .map(|span| {
            let span = span?;
            Ok((span.get("from")?, span.get("to")?, style_of(span.get("style")?)?))
        })
        .collect()
}

// { fg, bg, bold, dim, italic, underline, reverse }; a color is a name, '#rrggbb' or 0 to 255, and
// 'reset' is the terminal's. A modifier set to true adds it, false takes it off, nil leaves it.
fn style_of(table: LuaTable) -> LuaResult<Style> {
    let color = |name: &str| -> LuaResult<Option<Color>> {
        match table.get::<LuaValue>(name)? {
            LuaNil => Ok(None),
            LuaValue::Integer(n) => u8::try_from(n)
                .map(|n| Some(Color::Indexed(n)))
                .map_err(|_| LuaError::runtime(format!("{name}: a color index is 0 to 255"))),
            value => {
                let text = value.to_string()?;
                text.parse().map(Some).map_err(|_| LuaError::runtime(format!("{name}: unknown color {text}")))
            }
        }
    };
    let mut style = Style::new();
    if let Some(fg) = color("fg")? {
        style = style.fg(fg);
    }
    if let Some(bg) = color("bg")? {
        style = style.bg(bg);
    }
    for (name, modifier) in [
        ("bold", Modifier::BOLD),
        ("dim", Modifier::DIM),
        ("italic", Modifier::ITALIC),
        ("underline", Modifier::UNDERLINED),
        ("reverse", Modifier::REVERSED),
    ] {
        style = match table.get::<Option<bool>>(name)? {
            Some(true) => style.add_modifier(modifier),
            Some(false) => style.remove_modifier(modifier),
            None => style,
        };
    }
    Ok(style)
}

type LineArguments = (u16, u16, LuaUserDataRef<LuaBuffer>, usize, usize, usize, Option<LuaTable>, Option<usize>);

impl LuaUserData for LuaFrame {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("w", |_, this| Ok(this.frame.width()));
        fields.add_field_method_get("h", |_, this| Ok(this.frame.height()));
    }

    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut("text", |_, this, (x, y, text, style): (u16, u16, String, Option<LuaTable>)| {
            let style = style.map(style_of).transpose()?.unwrap_or_default();

            this.frame.text(x, y, &text, style);

            Ok(())
        });

        methods.add_method_mut("line", |_, this, arguments: LineArguments| {
            let (x, y, buf, n, col, tw, span_table, at) = arguments;
            let tw = tab_width(tw)?;
            let spans = spans(span_table)?;
            let buf = buf.0.borrow();

            Ok(this.frame.line(x, y, &buf.text().slice(..), n, col, tw, &spans, at))
        });

        methods.add_method("region", |_, this, (x, y, w, h): (u16, u16, u16, u16)| {
            Ok(LuaFrame { host: this.host.clone(), frame: this.frame.region(x, y, w, h) })
        });

        methods.add_method_mut("style", |_, this, style: LuaTable| {
            this.frame.style(style_of(style)?);

            Ok(())
        });

        methods.add_method_mut("clear", |_, this, ()| {
            this.frame.clear();

            Ok(())
        });

        methods.add_method_mut("cursor", |_, this, (x, y, name): (u16, u16, String)| {
            this.frame.cursor(x, y, shape(&name)?);

            Ok(())
        });

        methods.add_method("draw", |_, this, ()| {
            let mut screen = this.host.screen.borrow_mut();
            let screen = screen.as_mut().expect("a frame is made only once there is a screen");

            this.frame.draw(screen.as_mut()).map_err(LuaError::external)
        });
    }
}
