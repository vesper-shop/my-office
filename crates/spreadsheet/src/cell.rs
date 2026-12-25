use gridcraft_engine::core::Value;
use gridcraft_engine::model::{HAlign, PatternType, Sheet, Workbook};
use gridcraft_engine::numfmt::format_general_fit_in;
use gridcraft_engine::{core::CellRef, display};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellView {
    pub text: String,
    /// A number is never cut short, because the digits left would read as another number.
    pub number: bool,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub wrap: bool,
    pub align: Align,
    /// `None` is automatic.
    pub color: Option<[u8; 3]>,
    /// `None` shows the grid.
    pub fill: Option<[u8; 3]>,
}

impl CellView {
    pub(crate) fn new(book: &Workbook, sheet: &Sheet, at: CellRef) -> Option<Self> {
        let style = book.styles.get(sheet.style_id(at));
        let text = display::cell_text(book, sheet, at);
        let fill = (style.fill.pattern == PatternType::Solid)
            .then(|| style.fill.fg.resolve(&book.theme))
            .flatten();
        if text.is_empty() && fill.is_none() {
            return None;
        }
        let value = sheet.value(at);
        let number = matches!(value, Value::Number(_)) && !sheet.show_formulas;
        let align = match style.align.h {
            HAlign::Center | HAlign::CenterAcross | HAlign::Distributed => Align::Center,
            HAlign::Right => Align::Right,
            HAlign::General if number => Align::Right,
            HAlign::General if matches!(value, Value::Bool(_) | Value::Error(_)) => Align::Center,
            _ => Align::Left,
        };
        Some(Self {
            text,
            number,
            bold: style.font.bold,
            italic: style.font.italic,
            underline: style.font.underline != Default::default(),
            strike: style.font.strike,
            wrap: style.align.wrap && display::cell_can_wrap(book, sheet, at, &value),
            align,
            color: style.font.color.resolve(&book.theme),
            fill,
        })
    }
}

pub(crate) fn rounded(book: &Workbook, sheet: &Sheet, at: CellRef, width: usize) -> Option<String> {
    let general = book.styles.get(sheet.style_id(at)).num_fmt.as_str() == "General";
    match sheet.value(at) {
        Value::Number(number) if general => format_general_fit_in(number, width, book.region),
        _ => None,
    }
}
