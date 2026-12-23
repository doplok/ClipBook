"""Gera o ícone adaptativo (papel atrás, clipe na frente), a versão de uma cor e o banner do app,
a partir de icone_clipbook.png e banner_clipbook.webp. Uso: python3 arte/1.0/gerar_icones.py"""
import os
from collections import deque
from PIL import Image, ImageFilter, ImageChops, ImageDraw

AQUI = os.path.dirname(os.path.abspath(__file__))
RAIZ = os.path.dirname(os.path.dirname(AQUI))
RES = os.path.join(RAIZ, 'android/app/src/main/res')
art = Image.open(os.path.join(AQUI, 'icone_clipbook.png')).convert('RGB')

# --- o clipe: mais escuro que a vizinhança, perto de bordas nítidas (a sombra é borrada)
L = art.convert('L')
m = ImageChops.subtract(L.filter(ImageFilter.GaussianBlur(18)), L).point(lambda v: max(0, min(255, (v - 5) * 255 // 16)))
m = m.filter(ImageFilter.MinFilter(5)).filter(ImageFilter.MaxFilter(5))
E = L.filter(ImageFilter.FIND_EDGES).point(lambda v: 255 if v > 18 else 0).filter(ImageFilter.MaxFilter(21))
k = ImageChops.darker(m, E).filter(ImageFilter.MaxFilter(3)).filter(ImageFilter.MinFilter(3)).filter(ImageFilter.GaussianBlur(1.2))
# só os pedaços grandes, perto do meio (fora ficam a linha do chão e os cantos)
N = 512
b = k.resize((N, N)).point(lambda v: 255 if v > 90 else 0)
px = b.load()
visto = bytearray(N * N)
partes = []
for y in range(N):
    for x in range(N):
        if px[x, y] and not visto[y * N + x]:
            q, pts = deque([(x, y)]), []
            visto[y * N + x] = 1
            while q:
                a, c = q.popleft()
                pts.append((a, c))
                for dx in (-1, 0, 1):
                    for dy in (-1, 0, 1):
                        u, v = a + dx, c + dy
                        if 0 <= u < N and 0 <= v < N and px[u, v] and not visto[v * N + u]:
                            visto[v * N + u] = 1
                            q.append((u, v))
            partes.append(pts)
partes.sort(key=len, reverse=True)
fica = Image.new('L', (N, N), 0)
fp = fica.load()
for c in partes:
    cx = sum(p[0] for p in c) / len(c) - N / 2
    cy = sum(p[1] for p in c) / len(c) - N / 2
    if len(c) > len(partes[0]) * 0.04 and (cx * cx + cy * cy) ** 0.5 < N * 0.36:
        for a, v in c:
            fp[a, v] = 255
fica = fica.resize(art.size).filter(ImageFilter.MaxFilter(9))
clipe = ImageChops.darker(k, fica)

# --- o papel sem o clipe (a sombra fica: dá profundidade)
sem = art.filter(ImageFilter.MaxFilter(35)).filter(ImageFilter.GaussianBlur(6))
papel = Image.composite(sem, art, clipe.filter(ImageFilter.MaxFilter(15)).filter(ImageFilter.GaussianBlur(4)))

# a arte ocupa 62% da camada de 108 dp: o clipe cabe inteiro no círculo que nunca é cortado
ESCALA = 0.62


def camada(imagem, lado, fundo):
    c = fundo.resize((lado, lado)).filter(ImageFilter.GaussianBlur(lado / 18)) if fundo else Image.new('RGBA', (lado, lado), (0, 0, 0, 0))
    c = c.convert('RGBA')
    a = round(lado * ESCALA)
    meio = imagem.resize((a, a), Image.LANCZOS).convert('RGBA')
    if fundo:
        # bordas suaves, para não aparecer a emenda com o que vaza em volta
        borda = Image.new('L', (a, a), 0)
        ImageDraw.Draw(borda).rounded_rectangle([a * 0.04, a * 0.04, a * 0.96, a * 0.96], radius=a * 0.12, fill=255)
        meio.putalpha(borda.filter(ImageFilter.GaussianBlur(a * 0.03)))
    c.alpha_composite(meio, ((lado - a) // 2, (lado - a) // 2))
    return c


frente = art.copy()
frente.putalpha(clipe)
mono = Image.new('RGBA', art.size, (255, 255, 255, 0))
mono.putalpha(clipe.point(lambda v: 255 if v > 70 else 0).filter(ImageFilter.GaussianBlur(1)))
for pasta, lado in [('mdpi', 108), ('hdpi', 162), ('xhdpi', 216), ('xxhdpi', 324), ('xxxhdpi', 432)]:
    d = os.path.join(RES, f'mipmap-{pasta}')
    camada(papel, lado, papel).convert('RGB').save(os.path.join(d, 'ic_launcher_background.png'), optimize=True)
    camada(frente, lado, None).save(os.path.join(d, 'ic_launcher_foreground.png'), optimize=True)
    camada(mono, lado, None).save(os.path.join(d, 'ic_launcher_monochrome.png'), optimize=True)
    # o ícone antigo (Android 7): a arte inteira, com cantos arredondados
    l48 = lado * 48 // 108
    v = art.resize((l48, l48), Image.LANCZOS).convert('RGBA')
    r = Image.new('L', (l48, l48), 0)
    ImageDraw.Draw(r).rounded_rectangle([0, 0, l48 - 1, l48 - 1], radius=l48 * 0.18, fill=255)
    v.putalpha(r)
    v.save(os.path.join(d, 'ic_launcher.png'), optimize=True)

# --- o banner: o preto em volta vira transparente (o brilho fica), e numa versão menor
ban = Image.open(os.path.join(AQUI, 'banner_clipbook.webp')).convert('RGB')
W, H = ban.size
lb = ban.convert('L')
lp = lb.load()
fora = bytearray(W * H)
q = deque()
for x in range(W):
    for y in (0, H - 1):
        q.append((x, y))
for y in range(H):
    for x in (0, W - 1):
        q.append((x, y))
while q:
    x, y = q.popleft()
    if fora[y * W + x] or lp[x, y] > 70:
        continue
    fora[y * W + x] = 1
    for u, v in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
        if 0 <= u < W and 0 <= v < H and not fora[v * W + u]:
            q.append((u, v))
alfa = Image.frombytes('L', (W, H), bytes(255 if f else 0 for f in fora))
# fora do papel, o alfa vem do brilho (o preto some, o brilho fica)
brilho = lb.point(lambda v: max(0, min(255, (v - 8) * 255 // 90)))
alfa = Image.composite(brilho, Image.new('L', (W, H), 255), alfa)
cor = ban.copy()
cor.putalpha(alfa)
caixa = alfa.point(lambda v: 255 if v > 8 else 0).getbbox()
cor = cor.crop(caixa)
lw = 760
cor = cor.resize((lw, round(cor.height * lw / cor.width)), Image.LANCZOS)
cor.save(os.path.join(RAIZ, 'crates/clipbook_app/assets/banner_clipbook.png'), optimize=True)
print('ok', cor.size)
