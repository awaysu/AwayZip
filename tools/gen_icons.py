"""產生程式圖示：assets/awayzip.ico（Windows）、assets/awayzip.png（Linux）、assets/AwayZip.iconset（macOS，用 iconutil 轉 icns）。

同時產生程式內「關於」等處用的 assets/app.png。
來源是 assets/icon-src/app.png（1024×1024 的程式圖示）；沒有這個檔時改畫內建的藍色壓縮檔圖案。
用法（在專案根目錄）：python tools/gen_icons.py
"""
import os

from PIL import Image, ImageDraw

S = 1024  # 先畫大圖再縮小，邊緣才平滑


def draw() -> Image.Image:
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    p = lambda x, y: (x * S, y * S)

    def rect(x0, y0, x1, y1, fill, r=0.0, outline=None, width=0):
        d.rounded_rectangle([p(x0, y0), p(x1, y1)], radius=r * S, fill=fill, outline=outline, width=width)

    # 陰影
    rect(0.15, 0.10, 0.89, 0.95, (0, 0, 0, 40), r=0.09)
    # 盒子
    rect(0.12, 0.06, 0.86, 0.92, (74, 128, 226), r=0.09, outline=(44, 88, 176), width=int(S * 0.018))
    # 上方亮面
    rect(0.145, 0.085, 0.835, 0.30, (118, 160, 240), r=0.07)
    # 拉鍊齒
    for i in range(7):
        y0 = 0.10 + i * 0.07
        x0, x1 = (0.43, 0.51) if i % 2 == 0 else (0.47, 0.55)
        rect(x0, y0, x1, y0 + 0.05, (236, 242, 255) if i % 2 == 0 else (205, 218, 245), r=0.008)
    # 拉頭
    rect(0.38, 0.60, 0.60, 0.82, (48, 64, 104), r=0.035, outline=(30, 40, 70), width=int(S * 0.012))
    rect(0.45, 0.67, 0.53, 0.75, (150, 170, 210), r=0.01)
    return img


def main():
    root = os.path.join(os.path.dirname(__file__), "..", "assets")
    os.makedirs(root, exist_ok=True)
    src = os.path.join(root, "icon-src", "app.png")
    big = Image.open(src).convert("RGBA") if os.path.exists(src) else draw()
    # 裁掉四周的透明邊，再補成正方形：圖示在工作列上才會和其他程式一樣大
    box = big.getchannel("A").getbbox()
    if box:
        big = big.crop(box)
        n = max(big.size)
        sq = Image.new("RGBA", (n, n), (0, 0, 0, 0))
        sq.alpha_composite(big, ((n - big.width) // 2, (n - big.height) // 2))
        big = sq
    big.resize((256, 256), Image.LANCZOS).save(os.path.join(root, "app.png"))
    big.resize((256, 256), Image.LANCZOS).save(os.path.join(root, "awayzip.png"))
    big.resize((256, 256), Image.LANCZOS).save(
        os.path.join(root, "awayzip.ico"), sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    )
    # macOS 的圖示規範：1024 的畫布裡圖案佔 824
    mac = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    mac.alpha_composite(big.resize((824, 824), Image.LANCZOS), (100, 100))
    iconset = os.path.join(root, "AwayZip.iconset")
    os.makedirs(iconset, exist_ok=True)
    for n in (16, 32, 128, 256, 512):
        mac.resize((n, n), Image.LANCZOS).save(os.path.join(iconset, f"icon_{n}x{n}.png"))
        mac.resize((n * 2, n * 2), Image.LANCZOS).save(os.path.join(iconset, f"icon_{n}x{n}@2x.png"))
    print("ok")


if __name__ == "__main__":
    main()
