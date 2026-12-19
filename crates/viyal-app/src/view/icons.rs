//! Glyphs the kit doesn't ship, drawn on the kit's 16 point grid with a 1 point stroke.

use rune::Icon;

pub static ALL: Icon = Icon {
    name: "viyal-all",
    view: 16.0,
    body: r#"<path d="M2.5 2.5H6.5V6.5H2.5V2.5ZM9.5 2.5H13.5V6.5H9.5V2.5ZM2.5 9.5H6.5V13.5H2.5V9.5ZM9.5 9.5H13.5V13.5H9.5V9.5Z" stroke="currentColor"/>"#,
};

pub static RECENT: Icon = Icon {
    name: "viyal-recent",
    view: 16.0,
    body: r#"<path d="M8 4.5V8L10.5 9.5M14 8C14 11.3137 11.3137 14 8 14C4.68629 14 2 11.3137 2 8C2 4.68629 4.68629 2 8 2C11.3137 2 14 4.68629 14 8Z" stroke="currentColor"/>"#,
};

pub static TRASH: Icon = Icon {
    name: "viyal-trash",
    view: 16.0,
    body: r#"<path d="M2.5 4.5H13.5M6 4.5V2.5H10V4.5M4 4.5L4.75 13.5H11.25L12 4.5M6.5 7V11M9.5 7V11" stroke="currentColor"/>"#,
};

pub static TAG: Icon = Icon {
    name: "viyal-tag",
    view: 16.0,
    body: r#"<path d="M2.5 2.5H8L13.5 8L8 13.5L2.5 8V2.5Z" stroke="currentColor"/><circle cx="5.5" cy="5.5" r="1" fill="currentColor"/>"#,
};

pub static SET: Icon = Icon {
    name: "viyal-set",
    view: 16.0,
    body: r#"<path d="M8 2L14 5L8 8L2 5L8 2Z" stroke="currentColor" stroke-linejoin="round"/><path d="M2 8L8 11L14 8M2 11L8 14L14 11" stroke="currentColor" stroke-linejoin="round"/>"#,
};

pub static FILTER: Icon = Icon {
    name: "viyal-filter",
    view: 16.0,
    body: r#"<path d="M2 3.5H14M4.5 8H11.5M6.5 12.5H9.5" stroke="currentColor"/>"#,
};

pub static IMPORT: Icon = Icon {
    name: "viyal-import",
    view: 16.0,
    body: r#"<path d="M8 2V10M8 10L4.5 6.5M8 10L11.5 6.5M2.5 10.5V13.5H13.5V10.5" stroke="currentColor"/>"#,
};

pub static GLOBE: Icon = Icon {
    name: "viyal-globe",
    view: 16.0,
    body: r#"<path d="M14 8C14 11.3137 11.3137 14 8 14M14 8C14 4.68629 11.3137 2 8 2M14 8H2M8 14C4.68629 14 2 11.3137 2 8M8 14C9.5 12.5 10.5 10.5 10.5 8C10.5 5.5 9.5 3.5 8 2M8 14C6.5 12.5 5.5 10.5 5.5 8C5.5 5.5 6.5 3.5 8 2M2 8C2 4.68629 4.68629 2 8 2" stroke="currentColor"/>"#,
};

pub static GROUP: Icon = Icon {
    name: "viyal-group",
    view: 16.0,
    body: r#"<path d="M2.5 3.5H6.5L8 5H13.5V12.5H2.5V3.5Z" stroke="currentColor" stroke-linejoin="round"/>"#,
};

pub static SMART: Icon = Icon {
    name: "viyal-smart",
    view: 16.0,
    body: r#"<path d="M2.5 3.5H6.5L8 5H13.5V12.5H2.5V3.5Z" stroke="currentColor" stroke-linejoin="round"/><path d="M6 8.75H10M8 6.75V10.75" stroke="currentColor"/>"#,
};

pub static UPDATE: Icon = Icon {
    name: "viyal-update",
    view: 16.0,
    body: r#"<path d="M13.5 8A5.5 5.5 0 1 1 11.9 4.1M13.5 2.5V5.5H10.5" stroke="currentColor"/>"#,
};
