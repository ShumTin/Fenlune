const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const { Resvg } = require('@resvg/resvg-js')

const assets = path.resolve(__dirname, '../../assets')
const source = fs.readFileSync(path.join(assets, 'markdown-doc.svg'), 'utf8')
const sizes = [16, 20, 24, 28, 30, 32, 36, 40, 42, 48, 56, 60, 64, 72, 80, 96, 128, 256]

function frame(size) {
  // 详情列表的小图标只保留折角和月弧，避免把字形挤成一条黑线。
  let svg = source
  if (size <= 24) {
    svg = svg.replace('id="markdown"', 'id="markdown" display="none"')
      .replace('id="moon"', 'id="moon" transform="translate(-7 4) scale(1.14)"')
      .replace('stroke-width="1.8"', 'stroke-width="3.8"')
  }
  const image = new Resvg(svg, { fitTo: { mode: 'width', value: size } }).render()
  assert.equal(image.width, size)
  assert.equal(image.height, size)
  return image.asPng()
}

function encode(images) {
  const header = Buffer.alloc(6 + images.length * 16)
  header.writeUInt16LE(1, 2)
  header.writeUInt16LE(images.length, 4)
  let offset = header.length
  for (const [i, png] of images.entries()) {
    const entry = 6 + 16 * i
    header[entry] = header[entry + 1] = sizes[i] % 256
    header.writeUInt16LE(1, entry + 4)
    header.writeUInt16LE(32, entry + 6)
    header.writeUInt32LE(png.length, entry + 8)
    header.writeUInt32LE(offset, entry + 12)
    offset += png.length
  }
  return Buffer.concat([header, ...images])
}

fs.writeFileSync(path.join(assets, 'markdown-doc.ico'), encode(sizes.map(frame)))

// 安装向导使用原应用图标的字标和星芒，背景单独按竖幅构图。
const logo = fs.readFileSync(path.join(assets, 'fenlune.svg'), 'utf8')
const symbols = logo.slice(logo.indexOf('<defs>'), logo.indexOf('</defs>') + 7)
const banner = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="328" height="580" viewBox="0 0 164 290">
  ${symbols}
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2=".52" y2="1">
      <stop stop-color="#101729"/><stop offset=".48" stop-color="#202e4a"/><stop offset="1" stop-color="#657fb0"/>
    </linearGradient>
    <radialGradient id="light" cx=".25" cy=".75" r=".64">
      <stop stop-color="#c3d9ff" stop-opacity=".68"/><stop offset="1" stop-color="#97b8ff" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <path d="M0 0H164V290H0Z" fill="url(#sky)"/>
  <path d="M0 0H164V290H0Z" fill="url(#light)"/>
  <g fill="#e7efff">
    <circle cx="20" cy="49" r="1"/><circle cx="77" cy="32" r=".6"/><circle cx="127" cy="67" r="1.2"/>
    <circle cx="42" cy="75" r=".6"/><circle cx="147" cy="22" r=".65"/><circle cx="22" cy="137" r=".75"/>
    <circle cx="110" cy="171" r=".65"/><circle cx="54" cy="188" r="1"/><circle cx="140" cy="115" r=".6"/>
  </g>
  <use xlink:href="#fi-monogram" transform="translate(16 45) scale(1.38)" fill="url(#fi-pearl)" stroke="#fff"/>
  <path d="M0 235Q113 215 164 141V290H0Z" fill="#526d9f"/>
  <path d="M0 211Q87 257 164 181V290H0Z" fill="#344972"/>
  <path d="M0 254Q103 252 164 193V290H0Z" fill="#1b2743"/>
  <path d="M0 278Q123 251 164 141Q143 228 0 278Z" fill="url(#fi-pearl)" opacity=".84"/>
</svg>`

function bitmap(image) {
  const { width, height, pixels } = image
  const stride = (width * 3 + 3) & ~3
  const bmp = Buffer.alloc(54 + stride * height)
  bmp.write('BM')
  bmp.writeUInt32LE(bmp.length, 2)
  bmp.writeUInt32LE(54, 10)
  bmp.writeUInt32LE(40, 14)
  bmp.writeUInt32LE(width, 18)
  bmp.writeUInt32LE(height, 22)
  bmp.writeUInt16LE(1, 26)
  bmp.writeUInt16LE(24, 28)
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const offset = 54 + (height - 1 - y) * stride + x * 3
      const pixel = (y * width + x) * 4
      bmp[offset] = pixels[pixel + 2]
      bmp[offset + 1] = pixels[pixel + 1]
      bmp[offset + 2] = pixels[pixel]
    }
  }
  return bmp
}

fs.writeFileSync(path.join(__dirname, 'wizard.bmp'), bitmap(new Resvg(banner).render()))
