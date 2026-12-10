#!/usr/bin/env python3
"""Build the Sandhill crane mark V1.2 from one geometry.

    python3 docs/design/ui/brand/build.py          # SVGs
    node docs/design/ui/brand/render.mjs           # PNGs from them (needs Playwright)

Every version shares the same paths; only the colours change. The crane's
shape is Juanjose's own V1.2 design (2026-12-03): the paths follow the
outline of his drawing on a 1024 canvas, fitted as smooth curves and cleaned
by hand (the head, the eye and the tips). His picture is not part of the
repository. The small drawing is made from the same paths.
"""
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
# Navy, and the app's own colours beside it (Juanjose, 2026-11-14): Xcode's teal
# and red, as the file icons use, on a neutral white instead of cream.
NAVY, WHITE, TEAL, RED = "#142844", "#F5F5F7", "#67B7A4", "#FC6A5D"

# ---- the crane, flying right (units: the 1024 drawing canvas)
# The body, wings, neck, head, beak and legs are one outline, so they fill without
# seams; the stripe under the crown is a gap in it, and the eye a dot in that gap.
# Where the head meets the crown it runs a little under the crown, so no hairline
# of the tile shows between them.
CRANE = (
    "M396.7 60C375.6 98.1 382.6 149.6 399.8 187.6C405 198.9 412.9 208.9 418.1 219.7"
    "C396.8 199.2 378.2 173.8 361.3 149.5C357.5 152.3 357.9 179.3 358.2 184.6"
    "C360.3 217.6 374.6 250.9 397 275.3C421.2 301.8 451.5 321.2 477.5 345.7"
    "C519.8 385.4 551.2 433.4 564.3 490.4C569.6 513.5 576.3 560.3 562.1 580.1"
    "C551.8 567.5 543.6 549.1 532.4 535.1C509.8 506.7 482 482.2 451.2 463"
    "C393 426.6 326.7 412.5 263.6 387.4C186.1 356.6 141.2 330.4 79.6 274"
    "C75.5 283 77.1 292.6 79 302.5C86.6 342.6 112 375.6 146 396.9"
    "C142.3 397.5 134.4 391.5 131.1 389.9C118.2 383.8 105.4 375.3 91.9 371.3"
    "C92.3 381 95.9 389.8 100.1 398.8C114.7 430.4 140.5 451.6 171.1 466.9"
    "C177 469.9 206.2 479.9 208.2 482.3C185.5 477.7 159 466.5 138.2 463.3"
    "C147.8 495.5 181 522 212.1 532.4C224.7 536.6 237.8 538.7 250.9 540.6"
    "C233.3 544.1 214.4 536.9 196.7 538C211.4 564.9 244.7 584.1 274.3 589.6"
    "C286.1 591.7 298 591.5 309.8 593C303.8 594.6 271.1 597 269 598.6"
    "C282.9 614.3 304.8 624.7 325.6 627.2C332.6 628 339.6 627.3 346.3 628.6"
    "C339.9 630.2 332.9 631.2 326.9 633.4C344.1 646.6 370.4 652.8 392 652.9"
    "C401.1 652.9 411.8 651.4 419.9 652.5C409.1 660.2 398.6 668.3 389.6 678.1"
    "C385 683.2 381.2 689.6 376 694C370.4 698.8 362.8 702.3 356.2 705.7"
    "C330.7 718.6 302.7 726.4 274.9 732.3C259.4 735.6 242.9 739.5 228.2 745.3"
    "C233.9 758.6 271.2 757.8 274.3 759.3C248.5 768.3 222.1 780.1 198.2 792.9"
    "C222.4 806 264.4 808.7 290.4 800.4C289.8 803 264.3 825.6 260.4 829.5"
    "C237.8 852.1 214.1 874.7 188.7 894.1C170.7 907.8 145.6 923.6 140.5 946.6"
    "C169.7 936.5 191.4 909.3 213.7 888.7C255.7 849.8 298.3 811.4 345.1 778.3"
    "C344.9 780.6 336.4 791.3 334.6 793.8C330.5 799.5 328.5 804.2 325.1 809.6"
    "C319.8 818 310.5 825.4 303.7 832.6C279.2 858.4 255.1 885.1 229.1 909.3"
    "C215.6 921.8 201.1 932.4 189.2 946.5C187.1 949 179.8 960.7 179.9 963.7"
    "C206.3 955.1 224.5 933.3 243.1 913.8C268.6 886.9 293.7 859.5 320.5 833.8"
    "C329 825.7 337.2 816.7 346.9 809.9C351.5 806.6 357 805.6 361.5 802.1"
    "C383.6 785.1 426.5 744.7 448.9 733.8C454.3 731.2 509.6 721.1 522.3 717.6"
    "C566.6 705.5 609.4 686.6 645.5 657.9C686.4 625.4 715.5 582.3 741.9 537.7"
    "C758.3 510 778 468.5 800.9 446.6C813.6 434.5 829.2 430 845 423.6"
    "C852.2 420.6 857.1 414.2 864.2 411.3C871.8 408.3 880.6 407.2 888.5 405.1"
    "C908 399.8 925.2 393 944.2 386.1C922.9 383.1 883.6 391.6 864.5 387.2"
    "C859.1 385.9 854.7 382.6 850.4 379.3C845.3 382.2 839.8 385.2 835.6 388.5"
    "C839.3 390.5 847.4 394.6 841.6 399.7C831.5 408.7 808.1 407.7 795.7 412.3"
    "C782.7 417.1 773.4 429.5 765.5 440.4C726.1 495 701 547.9 631.4 569.4"
    "C624.3 571.6 593 576.8 587 574.5C601.9 554.5 609.8 529.5 614.3 505.1"
    "C641.1 360.9 538.5 273.7 462.5 168.5C447 147 431.6 125.3 418.7 102.1"
    "C411.2 88.6 405.8 71.7 396.7 60ZM839.8 397.1C841.4 395.5 838.9 393 837.3 394.6"
    "C835.6 396.2 838.1 398.7 839.8 397.1Z"
)
FEATHER = (
    "M346.3 241.7C341.8 256.9 345.1 275.5 348.6 291C358.4 333.8 383.8 388.4 420 415.2"
    "C446.3 434.7 479.5 442.9 505.1 463.8C521.6 477.2 536 491.5 548.1 509.1"
    "C552.5 515.5 555.6 523.4 560.7 528.5C557.5 498.4 552.7 472 539.7 444.2"
    "C505.5 370.9 456.1 343 398.3 293.2C379.7 277.1 363.5 259.2 346.3 241.7Z"
)
CROWN = (
    "M765.4 421.7C765.9 421.5 766.3 422.5 766.8 422.4C769.4 422 792 404.3 797.9 401.5"
    "C818.5 391.4 827 396 849.1 380.4C848.7 380 849.1 379.1 848.7 378.6"
    "C844.9 373.5 828.8 371.7 822.9 371.8C796.1 372.6 772.4 397.5 765.4 421.7Z"
)
# small sizes (64 px and below): a thicker neck, head, beak and legs, no eye
# stripe and a larger crown; the wings and the feather are as above
SM_CRANE = (
    "M396.8 60.2C375 98 382.3 149.2 399.7 187.3C404.6 198.2 411.9 207.8 417.4 218.4"
    "C400.9 208 374.4 166.8 361.2 149.6C357.9 156.2 358.1 164.7 358 172.1"
    "C357.6 208.1 369.9 243.9 393.5 271.3C417.5 299.2 448.9 319.1 475.7 344"
    "C517.7 383.1 550.4 432 563.8 488.2C569.7 513 577.6 557.6 562.1 579.8"
    "C550.5 566.7 543.8 549.7 533 535.9C509.9 506.3 480.8 481 448.8 461.5"
    "C391.8 426.8 326.1 412.1 264.5 387.7C192.2 359.2 137.5 326.8 79.9 274.3"
    "C73.7 285.3 78.3 301.4 81.4 312.9C91.2 348.6 115.3 376.1 145.3 396.6"
    "C137 395.9 105.7 375.6 92.2 371.5C92 382.2 97.1 393 101.9 402.4"
    "C116.6 431.5 143 453.9 172.4 467.5C183.8 472.7 196 476.1 207.4 481.7"
    "C186.9 480.8 160.8 465.9 138.6 463.6C145.9 496 184 523.6 214.2 533"
    "C225.7 536.7 238.4 537.1 249.7 540.8C231.9 543.1 214.7 537 197 538.1"
    "C210.5 566 244.9 583.9 274.1 589.5C285.3 591.7 297.8 590.1 308.5 593.3"
    "C296 595.1 280.9 594.4 269.2 598.8C284.1 614.6 304.4 624.7 326 627.2"
    "C332.4 627.9 339.3 627 345.3 628.8C339.4 630.2 332.8 631 327.4 633.6"
    "C345.4 647.2 370 652.9 392.3 652.9C401.3 652.9 410.2 651.6 419.2 652.5"
    "C411.5 660.4 401 666.6 392.9 674.7C385.4 682.3 379.9 692.5 370.2 697.8"
    "C364.5 700.9 357.8 699.3 351.8 701.5C334.6 707.8 318.3 715.4 300.4 720"
    "C281.7 724.9 262.7 728.4 244.1 733.7C238.6 735.2 227.2 737.1 224 742.3"
    "C217.3 753.2 241.7 758.3 240.1 763.9C239 767.8 206.8 781.8 201.2 784.6"
    "C198 786.2 188.8 790 192 794.9C202.2 811 258.3 808.5 265 813.5"
    "C263.6 821.6 246 835.2 239.6 841.6C224.7 856.5 208.7 870.8 192.1 883.8"
    "C180.3 893.1 167.5 901.4 156.6 911.7C151.4 916.6 127.1 944.5 136.2 951.7"
    "C144.1 957.8 175.3 933.1 181.6 927.8C194.3 917.2 205.4 904.8 217.3 893.4"
    "C232.3 879.3 247.5 865.3 263.2 851.9C273.5 843.2 287.7 827.6 300.3 823.6"
    "C296.5 834.4 280.7 848.2 272.4 856.9C257.9 871.9 243.9 887.5 228.5 901.7"
    "C219 910.5 208.7 918.6 199.2 927.5C193.1 933.4 167.9 958.3 176.1 967.6"
    "C180.3 972.5 192.2 965.5 196.5 963C214.8 952.3 228.7 937.3 243.4 922.4"
    "C275.8 889.5 305.7 853.6 340.4 822.9C347.7 816.4 356 812.8 364 807.4"
    "C370.4 803.1 376.1 797.9 382 793C402 776.5 421.1 758.4 442.9 744.3"
    "C449.8 739.8 456.9 738.7 464.3 735.8C468.9 734 471.4 729.5 476 727.8"
    "C484.1 724.8 493.5 723.9 501.9 722.1C515.6 719.3 529 715.9 542.4 711.6"
    "C563.4 704.8 584.2 696.3 603.6 685.5C612.1 680.8 620.2 674.6 628.9 670.3"
    "C635.7 667 636.4 674.4 642.2 673.9C647.6 673.4 653.9 666.6 657.9 663.3"
    "C697.9 629.8 728.9 585.5 754.4 540.2C769.5 513.2 789.7 468.7 814.9 450.8"
    "C824.5 443.9 835.8 440.4 846.7 435.8C855 432.2 861.7 425.7 870 422.3"
    "C878.6 418.8 888.2 417.7 897.1 415.1C909.9 411.5 922.3 406.8 934.8 402.3"
    "C946.4 398.2 974.8 390.6 982.5 382.6C977.4 376.1 961.9 376.4 953.9 375.5"
    "C925.5 372.3 896.2 373.9 868.2 379.3C861.8 380.6 855.3 380.1 849 381.3"
    "C847.2 381.6 826.2 387.7 823.9 388.4C819.3 390 817.1 394.7 812.4 396.2"
    "C803.8 399 793 398.2 786 404.8C778.3 412 774.8 424.9 769.5 433.9"
    "C765.7 440.4 761.1 446.5 756.9 452.7C745.8 469.1 734.2 489.5 720.6 503.7"
    "C706.3 518.4 683 533.5 666.1 546C643.2 563.1 638.8 569.5 609.2 573.6"
    "C602 574.6 594.4 575.8 587.4 574.4C598.8 554.8 607.7 536 612.6 513.5"
    "C644 369.6 545.1 281 468.1 176.1C451.2 153.1 434.6 129.8 420.4 105"
    "C412 90.4 407 73.7 396.8 60.2Z"
)
SM_CROWN = (
    "M753.7 435C759.6 432.6 767 431.5 772.4 428.5C783.7 422.1 792.9 412.4 804.8 407.1"
    "C825.8 397.9 842.7 398 861.2 381.2C857.6 377.5 854.7 372.4 850.3 369.7"
    "C844.6 366.3 837.7 365.1 831.2 364.3C792 359.6 757.4 398.1 753.7 435Z"
)
VB = (32, 32, 960, 960)  # the bird's box, centred, with a little room
CX, CY = VB[0] + VB[2] / 2, VB[1] + VB[3] / 2


def body(small=False):
    return SM_CRANE if small else CRANE


def layers(crane, feather, crown, small=False, show_feather=True):
    out = f'<path fill="{crane}" d="{body(small)}"/>'
    if show_feather:
        out += f'<path fill="{feather}" d="{FEATHER}"/>'
    return out + f'<path fill="{crown}" d="{SM_CROWN if small else CROWN}"/>'


def mark(crane, feather, crown, bg=None, small=False, show_feather=True, size=None, title="Sandhill"):
    vb = " ".join(map(str, VB))
    wh = f' width="{size}" height="{size}"' if size else ""
    b = f'<rect x="{VB[0]}" y="{VB[1]}" width="{VB[2]}" height="{VB[3]}" fill="{bg}"/>' if bg else ""
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}"{wh} role="img" aria-label="{title}">'
            f'<title>{title}</title>{b}{layers(crane, feather, crown, small, show_feather)}</svg>\n')


def app_icon(dark=True, small=False):
    """macOS app icon: 1024 canvas, 824 px rounded tile at 100 px (Apple's grid), crane centred on the tile,
    about four fifths of its height, as in Juanjose's V1.2 app icon."""
    s = 0.78 if small else 0.74
    tx, ty = 512 - CX * s, 512 - CY * s
    if dark:
        grad = '<linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1f3a5f"/><stop offset="1" stop-color="#142844"/></linearGradient>'
        crane = WHITE
    else:
        grad = '<linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#ececf0"/></linearGradient>'
        crane = NAVY
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" role="img" aria-label="Sandhill"><title>Sandhill</title>'
            f'<defs>{grad}</defs><rect x="100" y="100" width="824" height="824" rx="185" fill="url(#g)"/>'
            f'<g transform="translate({tx:.1f} {ty:.1f}) scale({s})">{layers(crane, TEAL, RED, small)}</g></svg>\n')


def session_icon(small=False):
    """A Sandhill session saved as one file (Juanjose, 2026-12-10, Q1220): a
    white page with its corner folded, as Finder draws documents, the crane
    in its colours, and the word SESSION under it. The small drawing (16
    and 32 px) has the small crane and no word, which would not read."""
    page = ('<path d="M232 92H664L832 260V932H232Z" fill="#FFFFFF" stroke="#C9CBD1" stroke-width="10" stroke-linejoin="round"/>'
            '<path d="M664 92V260H832" fill="#ECEDF1" stroke="#C9CBD1" stroke-width="10" stroke-linejoin="round"/>')
    if small:
        s = 0.52
        tx, ty = 532 - CX * s, 560 - CY * s
        word = ""
    else:
        s = 0.42
        tx, ty = 532 - CX * s, 470 - CY * s
        word = (f'<text x="532" y="812" text-anchor="middle" font-family="Helvetica Neue, Helvetica, Arial, sans-serif" '
                f'font-size="92" font-weight="700" letter-spacing="10" fill="{NAVY}">SESSION</text>')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" role="img" aria-label="Sandhill session">'
            f'<title>Sandhill session</title>{page}'
            f'<g transform="translate({tx:.1f} {ty:.1f}) scale({s})">{layers(NAVY, TEAL, RED, small)}</g>{word}</svg>\n')


def srgb(hex_color):
    h = hex_color.lstrip("#")
    return "srgb:" + ",".join(f"{int(h[i:i + 2], 16) / 255:.5f}" for i in (0, 2, 4)) + ",1.00000"


def icon_package():
    """The app icon as an Icon Composer document (macOS 26 and later): the
    system draws it in the Dock with a white tile and navy crane in light
    mode, a navy tile and white crane in dark, and tints or clears it as the
    user's icon style says (Juanjose, 2026-11-14: flat, white tile in light).
    Each part of the crane is its own layer so its colour can change; the
    1024 canvas is the whole tile, which the system shapes and shades."""
    s = 0.74 * 1024 / 824  # the crane's size on the tile, as in app_icon()
    tx, ty = 512 - CX * s, 512 - CY * s

    def art(d):
        return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">'
                f'<g transform="translate({tx:.2f} {ty:.2f}) scale({s:.5f})"><path fill="#000" d="{d}"/></g></svg>\n')

    def layer(name, base, specialized=()):
        entry = {"name": name, "image-name": f"{name}.svg", "glass": False}
        if specialized:
            entry["fill-specializations"] = [{"value": {"solid": srgb(base)}}] + [
                {"appearance": appearance, "value": {"solid": srgb(color)}} for appearance, color in specialized
            ]
        else:
            entry["fill"] = {"solid": srgb(base)}
        return entry

    document = {
        "fill-specializations": [
            {"value": {"solid": srgb(WHITE)}},
            {"appearance": "dark", "value": {"solid": srgb(NAVY)}},
        ],
        "groups": [{
            # Front to back.
            "layers": [
                layer("crown", RED),
                layer("feather", TEAL),
                # Tinted icons are drawn from brightness: a navy crane would
                # vanish into the tint, so it is white there as in dark.
                layer("crane", NAVY, [("dark", WHITE), ("tinted", WHITE)]),
            ],
            "shadow": {"kind": "neutral", "opacity": 0.35},
            "translucency": {"enabled": False, "value": 0.5},
            "specular": False,
        }],
        "supported-platforms": {"squares": ["macOS"]},
    }
    return {
        "icon.json": json.dumps(document, indent=2, sort_keys=True) + "\n",
        "Assets/crane.svg": art(body()),
        "Assets/feather.svg": art(FEATHER),
        "Assets/crown.svg": art(CROWN),
    }


FILES = {
    # full mark
    "crane/sandhill-crane-light.svg": mark(NAVY, TEAL, RED, bg=WHITE),
    "crane/sandhill-crane-dark.svg": mark(WHITE, TEAL, RED, bg=NAVY),
    "crane/sandhill-crane-on-light.svg": mark(NAVY, TEAL, RED),  # transparent, for light surfaces
    "crane/sandhill-crane-on-dark.svg": mark(WHITE, TEAL, RED),  # transparent, for dark surfaces
    # one colour: the feather keeps its own shape, with a gap around it; the crown sits on the head
    "crane/sandhill-crane-mono-navy.svg": mark(NAVY, NAVY, NAVY),
    "crane/sandhill-crane-mono-white.svg": mark(WHITE, WHITE, WHITE),
    # macOS menu bar template: black on transparent; macOS recolours it
    "crane/sandhill-crane-template.svg": mark("#000", "#000", "#000", small=True, show_feather=False, size=18),
    # small mark
    "small/sandhill-mark-64.svg": mark(NAVY, TEAL, RED, small=True, size=64),
    "small/sandhill-mark-32.svg": mark(NAVY, TEAL, RED, small=True, size=32),
    "small/sandhill-mark-24.svg": mark(NAVY, TEAL, RED, small=True, size=24),
    "small/sandhill-mark-16.svg": mark(NAVY, TEAL, RED, small=True, size=16),
    "small/sandhill-mark-16-dark.svg": mark(WHITE, TEAL, RED, small=True, size=16),
    # app icon (the dark one is the app's)
    "app-icon/app-icon-dark.svg": app_icon(True),
    "app-icon/app-icon-dark-small.svg": app_icon(True, small=True),
    "app-icon/app-icon-light.svg": app_icon(False),
    "app-icon/app-icon-light-small.svg": app_icon(False, small=True),
    # a session saved as one file, as Finder shows it (Q1220)
    "session-icon/session-icon.svg": session_icon(),
    "session-icon/session-icon-small.svg": session_icon(small=True),
}

# the app's icon sources; app/assets/icon/make.mjs makes the bundle icon from them
APP_ICONS = HERE.parents[3] / "app" / "assets" / "icon"
APP_FILES = {"source.svg": FILES["app-icon/app-icon-dark.svg"], "source-small.svg": FILES["app-icon/app-icon-dark-small.svg"]}
APP_FILES.update({f"Sandhill.icon/{rel}": text for rel, text in icon_package().items()})
# the session file's icon sources; app/assets/icon/make-session.sh makes its icns
APP_FILES.update({"session.svg": FILES["session-icon/session-icon.svg"],
                  "session-small.svg": FILES["session-icon/session-icon-small.svg"]})

if __name__ == "__main__":
    for rel, text in FILES.items():
        p = HERE / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    for name, text in APP_FILES.items():
        p = APP_ICONS / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    print(len(FILES), "SVGs written, and", len(APP_FILES), "app icon sources")
