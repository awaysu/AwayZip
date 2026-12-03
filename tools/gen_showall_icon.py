"""產生工作列「顯示全部檔案」圖示 assets/toolbar/showall.png（暫用，配色比照使用者畫的工作列圖示）。

兩張疊起來的文件加一隻眼睛。可以直接用自己畫的 128×128 PNG 取代這個檔案。
用法：python tools/gen_showall_icon.py
"""
import os

from PIL import Image, ImageDraw

NAVY = (40, 74, 111, 255)
LIGHT = (225, 243, 255, 255)
MID = (151, 201, 240, 255)
S = 512
W = int(S * 0.055)  # 線寬


def doc(d, x0, y0, x1, y1, fill):
    fold = (x1 - x0) * 0.3
    pts = [(x0, y0), (x1 - fold, y0), (x1, y0 + fold), (x1, y1), (x0, y1)]
    d.polygon(pts, fill=fill)
    d.line(pts + [pts[0]], fill=NAVY, width=W, joint="curve")
    d.line([(x1 - fold, y0), (x1 - fold, y0 + fold), (x1, y0 + fold)], fill=NAVY, width=W, joint="curve")


def main():
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    p = lambda v: v * S
    doc(d, p(0.30), p(0.08), p(0.86), p(0.70), MID)
    doc(d, p(0.14), p(0.20), p(0.70), p(0.86), LIGHT)
    for y in (0.42, 0.54):
        d.line([(p(0.25), p(y)), (p(0.52), p(y))], fill=NAVY, width=int(W * 0.8))
    # 眼睛
    cx, cy, rx, ry = p(0.66), p(0.74), p(0.25), p(0.15)
    d.ellipse([cx - rx, cy - ry, cx + rx, cy + ry], fill=LIGHT, outline=NAVY, width=W)
    r = p(0.085)
    d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=NAVY)
    out = os.path.join(os.path.dirname(__file__), "..", "assets", "toolbar", "showall.png")
    img.resize((128, 128), Image.LANCZOS).save(out)
    print(out)


if __name__ == "__main__":
    main()
