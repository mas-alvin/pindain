//! Clean-room inline SVG icon and illustration components matching `SPECIFICATION.md` §5.

use dioxus::prelude::*;

fn render_brand_svg(size: &str) -> Element {
    rsx! {
        svg {
            width: "{size}",
            height: "{size}",
            view_box: "0 0 32 32",
            fill: "none",
            rect { x: "1", y: "1", width: "30", height: "30", rx: "7.5", fill: "#0F766E" }
            path {
                d: "M4.8 9.0V6.3C4.8 5.47 5.47 4.8 6.3 4.8H9.0",
                stroke: "#5EEAD4",
                stroke_width: "1.35",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
            path {
                d: "M23.0 4.8H25.7C26.53 4.8 27.2 5.47 27.2 6.3V9.0",
                stroke: "#5EEAD4",
                stroke_width: "1.35",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
            path {
                d: "M4.8 23.0V25.7C4.8 26.53 5.47 27.2 6.3 27.2H9.0",
                stroke: "#5EEAD4",
                stroke_width: "1.35",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
            path {
                d: "M23.0 27.2H25.7C26.53 27.2 27.2 26.53 27.2 25.7V23.0",
                stroke: "#5EEAD4",
                stroke_width: "1.35",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
            path {
                d: "M8.8 8.2C8.8 7.2 9.6 6.4 10.6 6.4H18.2L23.2 11.4V23.8C23.2 24.8 22.4 25.6 21.4 25.6H10.6C9.6 25.6 8.8 24.8 8.8 23.8Z",
                fill: "#FFFFFF",
            }
            path {
                d: "M18.2 6.4V10.4C18.2 10.95 18.65 11.4 19.2 11.4H23.2Z",
                fill: "#99F6E4",
            }
            rect { x: "11.6", y: "9.4", width: "2.5", height: "10.2", rx: "1.25", fill: "#0F766E" }
            rect { x: "11.6", y: "9.4", width: "8.0", height: "6.8", rx: "3.4", fill: "#0F766E" }
            rect { x: "14.1", y: "11.3", width: "3.1", height: "3.0", rx: "1.5", fill: "#FFFFFF" }
            rect { x: "7.0", y: "21.0", width: "18.0", height: "2.0", rx: "1.0", fill: "#FF6B4A" }
            rect { x: "8.5", y: "21.65", width: "15.0", height: "0.7", rx: "0.35", fill: "#FFE0D6" }
        }
    }
}

/// Compact original `Pindain` brand emblem (`28x28`, `#0F766E` squircle with viewfinder corners, folded sheet `P`, and coral scan beam).
#[component]
pub fn IconBrandLogo() -> Element {
    render_brand_svg("28")
}

/// Larger `56x56` Pindain brand emblem for About & Identity sections.
#[component]
pub fn IconBrandLogoLarge() -> Element {
    render_brand_svg("56")
}

/// Confirm checkmark icon (`24x24`, `#19BCAA`) for capture toolbar.
#[component]
pub fn IconCheck() -> Element {
    rsx! {
        svg {
            width: "24",
            height: "24",
            view_box: "0 0 24 24",
            fill: "none",
            path {
                d: "M5 12.5L9.8 17.3L19.5 7.2",
                stroke: "#19BCAA",
                stroke_width: "2.6",
                stroke_linecap: "round",
                stroke_linejoin: "round"
            }
        }
    }
}

/// Cancel cross icon (`24x24`, `#FF5348`) for capture toolbar.
#[component]
pub fn IconCloseRed() -> Element {
    rsx! {
        svg {
            width: "24",
            height: "24",
            view_box: "0 0 24 24",
            fill: "none",
            path {
                d: "M6.5 6.5L17.5 17.5M17.5 6.5L6.5 17.5",
                stroke: "#FF5348",
                stroke_width: "2.4",
                stroke_linecap: "round"
            }
        }
    }
}

/// Toast exclamation indicator (`20x20`, `#FF6F6F`).
#[component]
pub fn IconErrTip() -> Element {
    rsx! {
        svg {
            width: "20",
            height: "20",
            view_box: "0 0 20 20",
            fill: "none",
            circle { cx: "10", cy: "10", r: "9", fill: "#FF6F6F" }
            rect { x: "9", y: "5", width: "2", height: "6.5", rx: "1", fill: "#FFFFFF" }
            circle { cx: "10", cy: "14", r: "1.2", fill: "#FFFFFF" }
        }
    }
}

/// Toast dismiss close button (`20x20`, `#FF6F6F`).
#[component]
pub fn IconCloseToast() -> Element {
    rsx! {
        svg {
            width: "20",
            height: "20",
            view_box: "0 0 20 20",
            fill: "none",
            path {
                d: "M5 5L15 15M15 5L5 15",
                stroke: "#FF6F6F",
                stroke_width: "1.8",
                stroke_linecap: "round"
            }
        }
    }
}

/// Folder icon (`23x20`) matching Save Path modal motif.
#[component]
pub fn IconFolder() -> Element {
    rsx! {
        svg {
            width: "23",
            height: "20",
            view_box: "0 0 24 20",
            fill: "none",
            path {
                d: "M1.5 4C1.5 2.9 2.4 2 3.5 2H9.2L11.2 4.5H20.5C21.6 4.5 22.5 5.4 22.5 6.5V16.5C22.5 17.6 21.6 18.5 20.5 18.5H3.5C2.4 18.5 1.5 17.6 1.5 16.5V4Z",
                fill: "#F5C75B"
            }
            path {
                d: "M1.5 6.5H22.5V16.5C22.5 17.6 21.6 18.5 20.5 18.5H3.5C2.4 18.5 1.5 17.6 1.5 16.5V6.5Z",
                fill: "#FAD475"
            }
        }
    }
}

/// Download completed status badge (`44x44`, `#19BCAA`).
#[component]
pub fn IconSuccessBadge() -> Element {
    rsx! {
        svg {
            width: "44",
            height: "44",
            view_box: "0 0 44 44",
            fill: "none",
            circle { cx: "22", cy: "22", r: "19", stroke: "#19BCAA", stroke_width: "4" }
            path {
                d: "M14 22.5L19.5 28L30.5 16.5",
                stroke: "#19BCAA",
                stroke_width: "4",
                stroke_linecap: "round",
                stroke_linejoin: "round"
            }
        }
    }
}

/// Download failed status badge (`44x44`, `#E02020`).
#[component]
pub fn IconWarningBadge() -> Element {
    rsx! {
        svg {
            width: "44",
            height: "44",
            view_box: "0 0 44 44",
            fill: "none",
            circle { cx: "22", cy: "22", r: "20", fill: "#E02020" }
            rect { x: "20", y: "11", width: "4", height: "13.5", rx: "2", fill: "#FFFFFF" }
            circle { cx: "22", cy: "30.5", r: "2.3", fill: "#FFFFFF" }
        }
    }
}

/// Animated teal OCR loading ring (`56x56`, `#19BCAA` matching Lottie token).
#[component]
pub fn IconOcrLoader() -> Element {
    rsx! {
        svg {
            class: "lottie-spinner",
            width: "56",
            height: "56",
            view_box: "0 0 56 56",
            fill: "none",
            circle { cx: "28", cy: "28", r: "22", stroke: "#E9F8F6", stroke_width: "5" }
            path {
                d: "M28 6A22 22 0 0 1 50 28",
                stroke: "#19BCAA",
                stroke_width: "5",
                stroke_linecap: "round"
            }
            circle { cx: "28", cy: "28", r: "8", fill: "#19BCAA", opacity: "0.2" }
        }
    }
}

/// Clean-room hero vector illustration for Home Quick-OCR Launcher (`720x300` viewport).
#[component]
pub fn HeroScannerIllustration() -> Element {
    rsx! {
        svg {
            width: "100%",
            height: "280",
            view_box: "0 0 720 300",
            fill: "none",
            // Ambient soft mint disc
            circle { cx: "110", cy: "120", r: "92", fill: "#E9F8F6" }
            circle { cx: "102", cy: "56", r: "5", fill: "#19BCAA" }
            // Laptop chassis
            rect { x: "260", y: "88", width: "268", height: "184", rx: "8", fill: "#9AD5CE" }
            rect { x: "272", y: "100", width: "244", height: "160", rx: "3", fill: "#FFFFFF" }
            // Laptop top menu bar
            rect { x: "272", y: "100", width: "244", height: "16", fill: "#156368" }
            rect { x: "186", y: "272", width: "416", height: "10", rx: "5", fill: "#86C8C1" }
            // Target photo inside crop frame
            rect { x: "338", y: "152", width: "102", height: "76", rx: "2", fill: "#F5F6F7", stroke: "#E2E8F0" }
            polygon { points: "352,216 376,178 398,216", fill: "#155E63" }
            polygon { points: "380,216 402,190 422,216", fill: "#19BCAA" }
            circle { cx: "412", cy: "174", r: "7", fill: "#EE6E52" }
            // Crop selection marquee (`#19BCAA`)
            rect { x: "326", y: "140", width: "126", height: "100", stroke: "#19BCAA", stroke_width: "2", fill: "none" }
            circle { cx: "326", cy: "140", r: "4", fill: "#FFFFFF", stroke: "#19BCAA", stroke_width: "2" }
            circle { cx: "452", cy: "140", r: "4", fill: "#FFFFFF", stroke: "#19BCAA", stroke_width: "2" }
            circle { cx: "326", cy: "240", r: "4", fill: "#FFFFFF", stroke: "#19BCAA", stroke_width: "2" }
            circle { cx: "452", cy: "240", r: "4", fill: "#FFFFFF", stroke: "#19BCAA", stroke_width: "2" }
            // Conversion directional arrow
            path {
                d: "M314 190H292M292 190L299 183M292 190L299 197",
                stroke: "#EE6E52",
                stroke_width: "2.5",
                stroke_linecap: "round",
                stroke_linejoin: "round"
            }
            // Floating OCR text sheet on left
            rect { x: "118", y: "48", width: "146", height: "184", rx: "6", fill: "#FFFFFF", stroke: "#E5E7EB" }
            text { x: "136", y: "82", fill: "#19BCAA", font_size: "28", font_weight: "600", font_family: "sans-serif", "T" }
            rect { x: "168", y: "66", width: "68", height: "5", rx: "2.5", fill: "#9DB2B2" }
            rect { x: "168", y: "78", width: "44", height: "5", rx: "2.5", fill: "#CBD5E1" }
            rect { x: "136", y: "106", width: "74", height: "5", rx: "2.5", fill: "#9DB2B2" }
            rect { x: "136", y: "124", width: "104", height: "5", rx: "2.5", fill: "#9DB2B2" }
            rect { x: "136", y: "142", width: "92", height: "5", rx: "2.5", fill: "#9DB2B2" }
            rect { x: "198", y: "196", width: "36", height: "12", rx: "3", fill: "#19BCAA" }
            // Topbar zoom callout card on top-right showing Pindain document emblem
            rect { x: "470", y: "28", width: "164", height: "72", rx: "6", fill: "#FFFFFF", stroke: "#0F766E", stroke_width: "1.5" }
            rect { x: "471", y: "44", width: "162", height: "28", fill: "#0F766E" }
            rect { x: "486", y: "49", width: "18", height: "18", rx: "4", fill: "#FFFFFF" }
            rect { x: "490", y: "52", width: "2.2", height: "8", rx: "1.1", fill: "#0F766E" }
            rect { x: "490", y: "52", width: "6.6", height: "5.2", rx: "2.6", fill: "#0F766E" }
            rect { x: "492.2", y: "53.6", width: "2.4", height: "2.0", rx: "1.0", fill: "#FFFFFF" }
            rect { x: "488.5", y: "61.8", width: "13", height: "1.8", rx: "0.9", fill: "#FF6B4A" }
            rect { x: "512", y: "54", width: "44", height: "4", rx: "2", fill: "#99F6E4" }
            rect { x: "512", y: "61", width: "28", height: "3", rx: "1.5", fill: "#5EEAD4" }
            circle { cx: "418", cy: "108", r: "16", stroke: "#EE6E52", stroke_width: "2", stroke_dasharray: "4 3", fill: "none" }
            // Right floating image card
            rect { x: "558", y: "136", width: "68", height: "86", rx: "4", fill: "#FFFFFF", stroke: "#E5E7EB" }
            polygon { points: "568,202 586,174 602,202", fill: "#155E63" }
            polygon { points: "588,202 604,182 616,202", fill: "#19BCAA" }
            circle { cx: "602", cy: "162", r: "5.5", fill: "#EE6E52" }
        }
    }
}

/// Clean-room OS Security & Privacy permission checklist illustration (`auth.html`).
#[component]
pub fn PermissionGuideIllustration() -> Element {
    rsx! {
        svg {
            width: "100%",
            height: "240",
            view_box: "0 0 560 240",
            fill: "none",
            rect { x: "20", y: "10", width: "520", height: "220", rx: "10", fill: "#2B2D30", stroke: "#44484D" }
            circle { cx: "42", cy: "28", r: "5", fill: "#FF5F56" }
            circle { cx: "58", cy: "28", r: "5", fill: "#FFBD2E" }
            circle { cx: "74", cy: "28", r: "5", fill: "#27C93F" }
            text { x: "280", y: "33", text_anchor: "middle", fill: "#E5E7EB", font_size: "12", font_family: "sans-serif", "Security & Privacy" }
            // Sidebar list
            rect { x: "36", y: "52", width: "168", height: "160", rx: "6", fill: "#1F2124" }
            rect { x: "42", y: "110", width: "156", height: "28", rx: "4", fill: "#1D70F1" }
            text { x: "56", y: "80", fill: "#9CA3AF", font_size: "12", font_family: "sans-serif", "Camera / Storage" }
            text { x: "56", y: "129", fill: "#FFFFFF", font_size: "12", font_weight: "600", font_family: "sans-serif", "Screen Recording" }
            text { x: "56", y: "168", fill: "#9CA3AF", font_size: "12", font_family: "sans-serif", "Accessibility" }
            // Right detail pane
            rect { x: "218", y: "52", width: "306", height: "160", rx: "6", fill: "#25272A" }
            text { x: "234", y: "78", fill: "#D1D5DB", font_size: "11.5", font_family: "sans-serif", "Allow PindainApp to capture screen / camera:" }
            rect { x: "234", y: "96", width: "274", height: "42", rx: "4", fill: "#1D1F22", stroke: "#3B3F46" }
            rect { x: "248", y: "109", width: "16", height: "16", rx: "3", fill: "#19BCAA" }
            path { d: "M251 117L255 121L261 113", stroke: "#FFFFFF", stroke_width: "2", stroke_linecap: "round" }
            text { x: "276", y: "121", fill: "#FFFFFF", font_size: "13", font_weight: "600", font_family: "sans-serif", "Pindain Document Scanner" }
        }
    }
}

/// Magnifying glass search icon (`16x16`, `#8C8C8C`).
#[component]
pub fn IconSearch() -> Element {
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 24 24", fill: "none",
            circle { cx: "11", cy: "11", r: "6.8", stroke: "#8C8C8C", stroke_width: "2" }
            path { d: "M16.2 16.2L20.5 20.5", stroke: "#8C8C8C", stroke_width: "2", stroke_linecap: "round" }
        }
    }
}

/// Compact infinity icon (`15x15`, `#6B4E1B`) for local-unlimited badge.
#[component]
pub fn IconInfinityBadge() -> Element {
    rsx! {
        svg { width: "16", height: "12", view_box: "0 0 24 14", fill: "none",
            path {
                d: "M7.5 11C4.5 11 2.5 9.2 2.5 7C2.5 4.8 4.5 3 7.5 3C10.5 3 13.5 11 16.5 11C19.5 11 21.5 9.2 21.5 7C21.5 4.8 19.5 3 16.5 3C13.5 3 10.5 11 7.5 11Z",
                stroke: "#6B4E1B",
                stroke_width: "2",
                stroke_linecap: "round",
                stroke_linejoin: "round"
            }
        }
    }
}

/// Warm golden crown badge icon (`20x20`).
#[component]
pub fn IconCrownGold() -> Element {
    rsx! {
        svg { width: "22", height: "22", view_box: "0 0 24 24", fill: "none",
            path {
                d: "M3.5 17.5L5.2 7.5L9.5 11.2L12 5.8L14.5 11.2L18.8 7.5L20.5 17.5H3.5Z",
                fill: "#DFAA5B",
                stroke: "#C88B32",
                stroke_width: "1.2",
                stroke_linejoin: "round"
            }
            rect { x: "4", y: "18.5", width: "16", height: "2", rx: "1", fill: "#C88B32" }
        }
    }
}

/// Quick tool: Smart Document Scanner icon (`24x24`, `#00B589`).
#[component]
pub fn IconToolScan() -> Element {
    rsx! {
        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none",
            path { d: "M4 8.5V6C4 4.9 4.9 4 6 4H8.5", stroke: "#00B589", stroke_width: "2.2", stroke_linecap: "round" }
            path { d: "M15.5 4H18C19.1 4 20 4.9 20 6V8.5", stroke: "#00B589", stroke_width: "2.2", stroke_linecap: "round" }
            path { d: "M4 15.5V18C4 19.1 4.9 20 6 20H8.5", stroke: "#00B589", stroke_width: "2.2", stroke_linecap: "round" }
            path { d: "M15.5 20H18C19.1 20 20 19.1 20 18V15.5", stroke: "#00B589", stroke_width: "2.2", stroke_linecap: "round" }
            rect { x: "4.5", y: "11", width: "15", height: "2.2", rx: "1.1", fill: "#00B589" }
            rect { x: "7.5", y: "7.5", width: "9", height: "1.8", rx: "0.9", fill: "#7ADCC3" }
            rect { x: "7.5", y: "14.8", width: "9", height: "1.8", rx: "0.9", fill: "#7ADCC3" }
        }
    }
}

/// Quick tool: PDF Tools emblem (`24x24`, `#F04E45`).
#[component]
pub fn IconToolPdf() -> Element {
    rsx! {
        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none",
            rect { x: "4", y: "3.5", width: "16", height: "17", rx: "3", fill: "#F04E45" }
            path {
                d: "M12 7.5C11.2 10.6 9.6 13.5 8 15.2C7.4 15.8 8.3 16.5 9.2 16C11.2 14.9 13.5 14.4 15.8 14.6C16.7 14.7 17 13.5 16.1 13.1C14.3 12.2 13 10 12.5 7.6C12.4 7.1 12.1 7.1 12 7.5Z",
                stroke: "#FFFFFF",
                stroke_width: "1.8",
                stroke_linecap: "round",
                stroke_linejoin: "round"
            }
        }
    }
}

/// Quick tool: Import Image gallery icon (`24x24`, `#2E7CF6`).
#[component]
pub fn IconToolImportImage() -> Element {
    rsx! {
        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none",
            rect { x: "3.5", y: "4.5", width: "17", height: "15", rx: "3", fill: "#2E7CF6" }
            circle { cx: "9", cy: "9.8", r: "1.8", fill: "#FFFFFF" }
            path { d: "M6 17L10.5 12.5L13.5 15.2L16.2 12L19 17H6Z", fill: "#FFFFFF" }
        }
    }
}

/// Quick tool: Import File folder-in icon (`24x24`, `#2E7CF6`).
#[component]
pub fn IconToolImportFile() -> Element {
    rsx! {
        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none",
            path {
                d: "M3 6.5C3 5.4 3.9 4.5 5 4.5H9.6L11.4 6.5H19C20.1 6.5 21 7.4 21 8.5V17.5C21 18.6 20.1 19.5 19 19.5H5C3.9 19.5 3 18.6 3 17.5V6.5Z",
                fill: "#2E7CF6"
            }
            path {
                d: "M15.5 13H9.2M9.2 13L11.7 10.5M9.2 13L11.7 15.5",
                stroke: "#FFFFFF",
                stroke_width: "2",
                stroke_linecap: "round",
                stroke_linejoin: "round"
            }
        }
    }
}

/// Quick tool: ID Card scan icon (`24x24`, `#16B89A`).
#[component]
pub fn IconToolIdCard() -> Element {
    rsx! {
        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none",
            rect { x: "3", y: "5.5", width: "18", height: "13", rx: "2.5", fill: "#16B89A" }
            circle { cx: "8.5", cy: "10.6", r: "2", fill: "#FFFFFF" }
            path { d: "M5.8 15.5C6.4 13.8 7.5 13.2 8.5 13.2C9.5 13.2 10.6 13.8 11.2 15.5", stroke: "#FFFFFF", stroke_width: "1.6", stroke_linecap: "round" }
            rect { x: "13.2", y: "9.5", width: "5", height: "1.8", rx: "0.9", fill: "#FFFFFF" }
            rect { x: "13.2", y: "13", width: "4", height: "1.8", rx: "0.9", fill: "#B8F2E6" }
        }
    }
}

/// Quick tool: Electronic Signature nib icon (`24x24`, `#16B89A`).
#[component]
pub fn IconToolSign() -> Element {
    rsx! {
        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none",
            path {
                d: "M17.5 4.5C15 5.2 11.5 8.5 9.8 13.5L13 15C16.8 12.2 19.2 8.5 19.5 5.5C19.6 4.8 18.6 4.2 17.5 4.5Z",
                fill: "#16B89A"
            }
            path { d: "M9.5 14L7.2 17.2", stroke: "#16B89A", stroke_width: "2", stroke_linecap: "round" }
            path { d: "M5 19C8 17.5 10.5 19.5 13.5 18.2C15.5 17.4 17.2 18.5 19 18.5", stroke: "#16B89A", stroke_width: "2", stroke_linecap: "round" }
        }
    }
}

/// Quick tool: QR Code scanner icon (`24x24`, `#16B89A`).
#[component]
pub fn IconToolQr() -> Element {
    rsx! {
        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none",
            rect { x: "4", y: "4", width: "6.5", height: "6.5", rx: "1.2", stroke: "#16B89A", stroke_width: "1.8" }
            rect { x: "6.2", y: "6.2", width: "2.1", height: "2.1", fill: "#16B89A" }
            rect { x: "13.5", y: "4", width: "6.5", height: "6.5", rx: "1.2", stroke: "#16B89A", stroke_width: "1.8" }
            rect { x: "15.7", y: "6.2", width: "2.1", height: "2.1", fill: "#16B89A" }
            rect { x: "4", y: "13.5", width: "6.5", height: "6.5", rx: "1.2", stroke: "#16B89A", stroke_width: "1.8" }
            rect { x: "6.2", y: "15.7", width: "2.1", height: "2.1", fill: "#16B89A" }
            rect { x: "13.8", y: "13.8", width: "2.5", height: "2.5", rx: "0.5", fill: "#16B89A" }
            rect { x: "17.5", y: "13.8", width: "2.5", height: "2.5", rx: "0.5", fill: "#16B89A" }
            rect { x: "13.8", y: "17.5", width: "2.5", height: "2.5", rx: "0.5", fill: "#16B89A" }
            rect { x: "17.5", y: "17.5", width: "2.5", height: "2.5", rx: "0.5", fill: "#7ADCC3" }
        }
    }
}

/// Quick tool: All Tools 4-tile grid icon (`24x24`, `#16B89A`).
#[component]
pub fn IconToolAllGrid() -> Element {
    rsx! {
        svg { width: "24", height: "24", view_box: "0 0 24 24", fill: "none",
            rect { x: "4", y: "4", width: "7", height: "7", rx: "1.8", fill: "#16B89A" }
            rect { x: "13", y: "4", width: "7", height: "7", rx: "1.8", fill: "#16B89A" }
            rect { x: "4", y: "13", width: "7", height: "7", rx: "1.8", fill: "#16B89A" }
            rect { x: "13", y: "13", width: "7", height: "7", rx: "1.8", fill: "#6EE7B7" }
        }
    }
}

/// Tiny stacked page icon (`12x12`, `#999999`) beside document timestamp.
#[component]
pub fn IconDocPageCount() -> Element {
    rsx! {
        svg { width: "12", height: "12", view_box: "0 0 16 16", fill: "none",
            rect { x: "3", y: "3.5", width: "8", height: "10", rx: "1.2", stroke: "#999999", stroke_width: "1.3" }
            path { d: "M6 2H12C12.6 2 13 2.4 13 3V11", stroke: "#999999", stroke_width: "1.3", stroke_linecap: "round" }
        }
    }
}

/// Teal 4-point sparkle icon (`14x14`, `#00B589`) matching the `Ke Word` pill.
#[component]
pub fn IconSparkle() -> Element {
    rsx! {
        svg { width: "14", height: "14", view_box: "0 0 20 20", fill: "none",
            path {
                d: "M9 2L10.7 6.8L15.5 8.5L10.7 10.2L9 15L7.3 10.2L2.5 8.5L7.3 6.8L9 2Z",
                fill: "#00B589"
            }
            circle { cx: "15.5", cy: "14.5", r: "1.5", fill: "#5EEAD4" }
        }
    }
}

/// White camera icon (`26x26`) inside the circular mobile FAB.
#[component]
pub fn IconCameraWhite() -> Element {
    rsx! {
        svg { width: "26", height: "26", view_box: "0 0 24 24", fill: "none",
            path {
                d: "M4 8.5C4 7.4 4.9 6.5 6 6.5H8.2L9.6 4.5H14.4L15.8 6.5H18C19.1 6.5 20 7.4 20 8.5V17.5C20 18.6 19.1 19.5 18 19.5H6C4.9 19.5 4 18.6 4 17.5V8.5Z",
                fill: "#FFFFFF"
            }
            circle { cx: "12", cy: "13", r: "3.4", fill: "#00B589" }
            circle { cx: "12", cy: "13", r: "1.7", fill: "#FFFFFF" }
        }
    }
}

/// Navigation icon: Home (`Beranda`).
#[component]
pub fn IconNavHome(active: bool) -> Element {
    let color = if active { "#00B589" } else { "#9AA0A6" };
    rsx! {
        svg { width: "21", height: "21", view_box: "0 0 24 24", fill: "none",
            if active {
                path { d: "M4 10.8L12 4L20 10.8V19.5C20 20.1 19.6 20.5 19 20.5H14.5V14.5H9.5V20.5H5C4.4 20.5 4 20.1 4 19.5V10.8Z", fill: "{color}" }
            } else {
                path { d: "M4 10.8L12 4L20 10.8V19.5C20 20.1 19.6 20.5 19 20.5H14.5V14.5H9.5V20.5H5C4.4 20.5 4 20.1 4 19.5V10.8Z", stroke: "{color}", stroke_width: "1.8", stroke_linejoin: "round" }
            }
        }
    }
}

/// Navigation icon: Files (`File Saya`).
#[component]
pub fn IconNavFiles(active: bool) -> Element {
    let color = if active { "#00B589" } else { "#9AA0A6" };
    let line_color = if active { "#FFFFFF" } else { "#9AA0A6" };
    rsx! {
        svg { width: "21", height: "21", view_box: "0 0 24 24", fill: "none",
            if active {
                rect { x: "5", y: "3.5", width: "14", height: "17", rx: "2.2", fill: "{color}" }
                rect { x: "8.5", y: "9", width: "7", height: "1.8", rx: "0.9", fill: "{line_color}" }
                rect { x: "8.5", y: "13", width: "5", height: "1.8", rx: "0.9", fill: "{line_color}" }
            } else {
                rect { x: "5", y: "3.5", width: "14", height: "17", rx: "2.2", stroke: "{color}", stroke_width: "1.8" }
                rect { x: "8.5", y: "9", width: "7", height: "1.6", rx: "0.8", fill: "{line_color}" }
                rect { x: "8.5", y: "13", width: "5", height: "1.6", rx: "0.8", fill: "{line_color}" }
            }
        }
    }
}

/// Navigation icon: Tools (`Alat`).
#[component]
pub fn IconNavTools(active: bool) -> Element {
    let color = if active { "#00B589" } else { "#9AA0A6" };
    rsx! {
        svg { width: "21", height: "21", view_box: "0 0 24 24", fill: "none",
            rect { x: "4.5", y: "4.5", width: "6.5", height: "6.5", rx: "1.5", fill: "{color}" }
            rect { x: "13", y: "4.5", width: "6.5", height: "6.5", rx: "1.5", fill: "{color}" }
            rect { x: "4.5", y: "13", width: "6.5", height: "6.5", rx: "1.5", fill: "{color}" }
            rect { x: "13", y: "13", width: "6.5", height: "6.5", rx: "1.5", fill: "{color}" }
        }
    }
}

/// Navigation icon: Profile / Settings (`Saya`).
#[component]
pub fn IconNavMe(active: bool) -> Element {
    let color = if active { "#00B589" } else { "#9AA0A6" };
    rsx! {
        svg { width: "21", height: "21", view_box: "0 0 24 24", fill: "none",
            circle { cx: "12", cy: "8.5", r: "3.8", fill: "{color}" }
            path {
                d: "M5 19.5C5.6 15.8 8.4 14 12 14C15.6 14 18.4 15.8 19 19.5",
                fill: "{color}"
            }
        }
    }
}

/// Navigation icon: Quick OCR / Studio (`18x18`).
#[component]
pub fn IconNavOcr(active: bool) -> Element {
    let color = if active { "#00B589" } else { "#64748B" };
    rsx! {
        svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "none",
            path { d: "M4 8V5.5C4 4.7 4.7 4 5.5 4H8", stroke: "{color}", stroke_width: "2", stroke_linecap: "round" }
            path { d: "M16 4H18.5C19.3 4 20 4.7 20 5.5V8", stroke: "{color}", stroke_width: "2", stroke_linecap: "round" }
            path { d: "M4 16V18.5C4 19.3 4.7 20 5.5 20H8", stroke: "{color}", stroke_width: "2", stroke_linecap: "round" }
            path { d: "M16 20H18.5C19.3 20 20 19.3 20 18.5V16", stroke: "{color}", stroke_width: "2", stroke_linecap: "round" }
            path { d: "M8 10H16M12 10V16", stroke: "{color}", stroke_width: "2", stroke_linecap: "round" }
        }
    }
}

/// Back arrow icon (`18x18`).
#[component]
pub fn IconArrowLeft() -> Element {
    rsx! {
        svg { width: "18", height: "18", view_box: "0 0 24 24", fill: "none",
            path { d: "M15 5L8 12L15 19", stroke: "#212121", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round" }
        }
    }
}

/// Grid view toggle icon (`16x16`).
#[component]
pub fn IconGridView(active: bool) -> Element {
    let color = if active { "#00B589" } else { "#64748B" };
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 20 20", fill: "none",
            rect { x: "3", y: "3", width: "6", height: "6", rx: "1", stroke: "{color}", stroke_width: "1.6" }
            rect { x: "11", y: "3", width: "6", height: "6", rx: "1", stroke: "{color}", stroke_width: "1.6" }
            rect { x: "3", y: "11", width: "6", height: "6", rx: "1", stroke: "{color}", stroke_width: "1.6" }
            rect { x: "11", y: "11", width: "6", height: "6", rx: "1", stroke: "{color}", stroke_width: "1.6" }
        }
    }
}

/// List view toggle icon (`16x16`).
#[component]
pub fn IconListView(active: bool) -> Element {
    let color = if active { "#00B589" } else { "#64748B" };
    rsx! {
        svg { width: "16", height: "16", view_box: "0 0 20 20", fill: "none",
            rect { x: "3", y: "4", width: "14", height: "2", rx: "1", fill: "{color}" }
            rect { x: "3", y: "9", width: "14", height: "2", rx: "1", fill: "{color}" }
            rect { x: "3", y: "14", width: "10", height: "2", rx: "1", fill: "{color}" }
        }
    }
}
