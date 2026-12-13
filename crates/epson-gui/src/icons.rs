//! The navigation and action glyphs share a 24-point grid.
use rune::Icon;

macro_rules! glyph {
    ($id:ident, $path:literal) => {
        pub static $id: Icon = Icon {
            name: stringify!($id),
            view: 24.,
            body: concat!(r#"<path stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round" d=""#, $path, r#""/>"#),
        };
    };
}

glyph!(
    DASHBOARD,
    "M3 4Q3 3 4 3H9Q10 3 10 4V9Q10 10 9 10H4Q3 10 3 9ZM14 4Q14 3 15 3H20Q21 3 21 4V9Q21 10 20 10H15Q14 10 14 9ZM3 15Q3 14 4 14H9Q10 14 10 15V20Q10 21 9 21H4Q3 21 3 20ZM14 15Q14 14 15 14H20Q21 14 21 15V20Q21 21 20 21H15Q14 21 14 20Z"
);
glyph!(
    PRINTER,
    "M6 8V3H18V8M6 17H4Q2 17 2 15V10Q2 8 4 8H20Q22 8 22 10V15Q22 17 20 17H18M6 14H18V21H6ZM17 11H18"
);
glyph!(
    SCANNER,
    "M3 9V5Q3 3 5 3H9M15 3H19Q21 3 21 5V9M21 15V19Q21 21 19 21H15M9 21H5Q3 21 3 19V15M2 12H22M7 8H17M7 16H14"
);
glyph!(
    WIFI,
    "M2 8Q12 -1 22 8M5.5 12Q12 6 18.5 12M9 16Q12 13 15 16M11.9 20h.2"
);
glyph!(
    WRENCH,
    "M21 7a6 6 0 0 1-8 7l-6.5 6.5a2.2 2.2 0 0 1-3-3L10 11a6 6 0 0 1 7-8l-4 4 4 4Z"
);
glyph!(
    SETTINGS,
    "M9.5 2h5l.6 2.6 1.8 1 2.6-.7 2.4 4.2L20 11v2l1.9 1.9-2.4 4.2-2.6-.7-1.8 1-.6 2.6h-5l-.6-2.6-1.8-1-2.6.7-2.4-4.2L4 13v-2L2.1 9.1l2.4-4.2 2.6.7 1.8-1ZM15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0"
);
glyph!(SEARCH, "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6");
glyph!(REFRESH, "M20 10a8 8 0 1 0-1 6M20 4v6h-6");
glyph!(NEXT, "M9 6l6 6-6 6");
glyph!(DOWN, "M6 9l6 6 6-6");
glyph!(CLOSE, "M6 6l12 12M6 18L18 6");
glyph!(TEST, "M5 3h10l4 4v14H5zM14 3v5h5M9 12h6M9 16h4");
glyph!(NOZZLE, "M3 5h6v2h6v2h6M3 10h6v2h6v2h6M3 15h6v2h6v2h6");
glyph!(
    CLEAN,
    "M10 4q1 8 8 9-7 1-8 9-1-8-8-9 7-1 8-9ZM18 2v6M15 5h6"
);
glyph!(
    USB,
    "M12 19V2M9 5l3-3 3 3M12 16l-6-4V8M12 14l6-4V7M17 6h2v2h-2ZM7 8a1 1 0 1 1-2 0 1 1 0 1 1 2 0M14 20a2 2 0 1 1-4 0 2 2 0 1 1 4 0"
);
glyph!(
    DIRECT,
    "M5 19a10 10 0 0 1 0-14M19 5a10 10 0 0 1 0 14M8 16a6 6 0 0 1 0-8M16 8a6 6 0 0 1 0 8M14 12a2 2 0 1 1-4 0 2 2 0 1 1 4 0"
);
glyph!(
    ALIGN,
    "M12 2v20M4 5h5v5H4zM15 5h5v5h-5zM4 14h5v5H4zM15 14h5v5h-5z"
);
glyph!(
    DROP,
    "M12 2Q5 10 5 14a7 7 0 0 0 14 0q0-4-7-12ZM8.5 14q0 3 3 3.5"
);
glyph!(FOLDER, "M3 7V5q0-1 1-1h6l2 3h8q1 0 1 1v11H3ZM3 10h18");
pub static INK: Icon = Icon {
    name: "ink",
    view: 24.,
    body: r#"<path fill="currentColor" d="M12 1Q4 10 4 14a8 8 0 0 0 16 0q0-4-8-13Z"/>"#,
};
