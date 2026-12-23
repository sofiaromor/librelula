import { useId } from "react";

// Todos miden 60 × 250 y llevan el adorno en los primeros 44 de alto: es lo que
// asoma por encima del libro cuando se cierra.
const CLUB_COLORS = [
  ["#7a2f3b", "#a14a55"], ["#2f5a53", "#4c8074"], ["#3a4a7a", "#5b6ea6"],
  ["#75522a", "#a37a42"], ["#5a3d74", "#8060a0"], ["#2f6078", "#4f8aa5"],
];
const GOLD = "#e3b75a";

const star = (x, y, r, fill = GOLD) => (
  <path key={`${x}-${y}`} fill={fill} d={`M${x} ${y - r}l${r * .28} ${r * .72} ${r * .72} ${r * .28}-${r * .72} ${r * .28}-${r * .28} ${r * .72}-${r * .28}-${r * .72}-${r * .72}-${r * .28} ${r * .72}-${r * .28}z`} />
);

function Clasico({ fill }) {
  return <>
    <defs><linearGradient id={fill}><stop stopColor="#8e2f35" /><stop offset=".45" stopColor="#c4515a" /><stop offset="1" stopColor="#92333a" /></linearGradient></defs>
    <path fill={`url(#${fill})`} d="M12 0h36v250l-18-18-18 18z" />
    <path fill="none" stroke={GOLD} strokeWidth="1.6" d="M17 0v236M43 0v236" />
    {star(30, 24, 11)}{star(30, 120, 7)}{star(30, 205, 7)}
  </>;
}

function Gato() {
  return <>
    <rect x="6" y="40" width="48" height="208" rx="7" fill="#e2a24a" />
    <rect x="10" y="44" width="40" height="200" rx="5" fill="none" stroke="#fbe6bd" strokeWidth="1.4" strokeDasharray="4 3" />
    <path fill="#2c2730" d="M15 46c-3 34-6 70 1 92 5 15 23 15 28 0 7-22 4-58 1-92z" />
    <path fill="none" stroke="#2c2730" strokeWidth="8" strokeLinecap="round" d="M30 146c-1 24 14 28 12 46-2 15-20 16-22 4" />
    <path fill="#2c2730" d="M9 25C8 14 8 6 10 1c6 2 11 6 14 9 4-1 8-1 12 0 3-3 8-7 14-9 2 5 2 13 1 24 0 15-9 24-21 24S9 40 9 25z" />
    <path fill="#c98a8f" d="M13 7c3 1 5 3 7 5l-6 6c-1-4-1-8-1-11zM47 7c-3 1-5 3-7 5l6 6c1-4 1-8 1-11z" />
    <ellipse cx="21" cy="26" rx="5" ry="5.6" fill="#f2d25f" /><ellipse cx="39" cy="26" rx="5" ry="5.6" fill="#f2d25f" />
    <ellipse cx="21" cy="26" rx="1.7" ry="4.6" fill="#1c181f" /><ellipse cx="39" cy="26" rx="1.7" ry="4.6" fill="#1c181f" />
    <path fill="#e8a3a3" d="M27.5 33h5L30 36z" />
    <path fill="none" stroke="#f5ead9" strokeWidth=".9" strokeLinecap="round" d="M16 35 5 33M16 38 6 41M44 35l11-2M44 38l10 3M30 36v3m0 0c-2 2-4 2-5 1m5-1c2 2 4 2 5 1" />
  </>;
}

function Herbario() {
  const leaves = [66, 88, 110, 132, 154, 176, 198];
  return <>
    <path fill="none" stroke="#5d8a55" strokeWidth="3" d="M30 60V20" />
    <path fill="#7fae6c" d="M30 26C12 26 7 14 7 5c14-1 23 7 23 21z" /><path fill="#5d9158" d="M30 30c0-15 9-24 24-23 0 12-8 23-24 23z" />
    <path fill="none" stroke="#e8f1d8" strokeWidth="1" d="M11 8c8 4 14 9 19 18M50 10c-8 4-15 10-20 19" />
    <rect x="6" y="42" width="48" height="206" rx="7" fill="#2f4f3f" />
    <rect x="10" y="46" width="40" height="198" rx="5" fill="none" stroke="#a9bf8d" strokeWidth="1.2" />
    <path fill="none" stroke="#dfe8c8" strokeWidth="1.8" d="M30 228V56" />
    {leaves.map((y, i) => <g key={y} fill={i % 2 ? "#c4d6a3" : "#dfe8c8"}>
      <path d={`M30 ${y + 14}c-13 1-17-7-16-16 9 0 16 5 16 16z`} /><path d={`M30 ${y + 22}c13 1 17-7 16-16-9 0-16 5-16 16z`} />
    </g>)}
    <circle cx="30" cy="56" r="4" fill="#e99a86" /><circle cx="24" cy="62" r="3" fill="#f2bba8" /><circle cx="36" cy="62" r="3" fill="#f2bba8" />
  </>;
}

function Torre() {
  const rows = [
    [["#a94f4a", 9], ["#e0b45c", 7], ["#3f6f6a", 10], ["#ecdcc0", 6], ["#54618f", 8]],
    [["#54618f", 8], ["#ecdcc0", 9], ["#a94f4a", 6], ["#6d8a55", 10], ["#e0b45c", 7]],
    [["#6d8a55", 7], ["#a94f4a", 10], ["#ecdcc0", 7], ["#8a5c8f", 8], ["#3f6f6a", 8]],
    [["#e0b45c", 10], ["#3f6f6a", 6], ["#8a5c8f", 9], ["#a94f4a", 8], ["#ecdcc0", 7]],
  ];
  return <>
    <g><rect x="9" y="33" width="42" height="10" rx="2" fill="#a94f4a" /><rect x="13" y="23" width="36" height="10" rx="2" fill="#e0b45c" />
      <rect x="10" y="13" width="34" height="10" rx="2" fill="#3f6f6a" /><path fill="#54618f" d="m17 3 28-1 .4 10-28 1z" />
      <path stroke="#fff4dd" strokeWidth="1.5" opacity=".8" d="M15 36v4M45 36v4M19 26v4M43 26v4M16 16v4M38 16v4" /></g>
    <rect x="5" y="43" width="50" height="205" rx="5" fill="#6b4329" /><rect x="8" y="46" width="44" height="199" rx="3" fill="#3d2618" />
    {rows.map((row, r) => {
      const base = 92 + r * 50;
      return <g key={base}>{row.map(([color, w], i) => {
        const x = 10 + row.slice(0, i).reduce((sum, item) => sum + item[1], 0);
        const h = 30 + ((i * 7 + r * 5) % 11);
        return <g key={x}><rect x={x} y={base - h} width={w - .8} height={h} rx="1" fill={color} /><path stroke="#fff4dd" opacity=".6" d={`M${x + 1.5} ${base - h + 6}h${w - 4}M${x + 1.5} ${base - 6}h${w - 4}`} /></g>;
      })}<rect x="8" y={base} width="44" height="4" fill="#8b5a37" /></g>;
    })}
  </>;
}

function Luna({ fill }) {
  return <>
    <defs><linearGradient id={fill} x2="0" y2="1"><stop stopColor="#222a55" /><stop offset="1" stopColor="#52497f" /></linearGradient></defs>
    <path fill={`url(#${fill})`} d="M6 30a24 28 0 0 1 48 0v211a7 7 0 0 1-7 7H13a7 7 0 0 1-7-7z" />
    <path fill="none" stroke={GOLD} strokeWidth="1.3" d="M10 31a20 24 0 0 1 40 0v209a4 4 0 0 1-4 4H14a4 4 0 0 1-4-4z" />
    <path fill="#f3dc9a" d="M36 12a14 14 0 1 0 6 21 12.5 12.5 0 0 1-6-21z" />{star(39, 21, 5, "#fff3cc")}
    {[[66, 5], [96, -4], [128, null], [160, -4], [190, 5]].map(([y, bulge], i) => <g key={y} transform={i > 2 ? "translate(60) scale(-1 1)" : undefined}>
      <circle cx="30" cy={y} r="11" fill="#f3e3b5" />
      {bulge === null
        ? <g fill="#dcc78f"><circle cx="26" cy="125" r="2.5" /><circle cx="34" cy="131" r="3" /><circle cx="28" cy="134" r="1.5" /></g>
        : <path fill="#2c3160" d={`M30 ${y - 11}a11 11 0 0 0 0 22 ${Math.abs(bulge)} 11 0 0 ${bulge > 0 ? 0 : 1} 0-22z`} />}
      <circle cx="30" cy={y} r="11" fill="none" stroke={GOLD} strokeWidth=".9" />
    </g>)}
    {star(17, 81, 3)}{star(44, 111, 4)}{star(16, 144, 4)}{star(44, 175, 3)}{star(30, 222, 9)}{star(18, 211, 3)}{star(43, 233, 3)}
  </>;
}

function Vidriera({ clip }) {
  const c = ["#c8483f", "#e6a93c", "#3d7f9c", "#4f9169", "#7a4f92", "#e2795a", "#79b4c4"];
  const cells = [];
  for (let r = 0; r < 7; r += 1) {
    const y = 48 + r * 28;
    cells.push(<g key={y}><path fill={c[r % 7]} d={`M6 ${y}h24L6 ${y + 28}z`} /><path fill={c[(r + 2) % 7]} d={`M30 ${y} 6 ${y + 28}h24z`} />
      <path fill={c[(r + 4) % 7]} d={`M30 ${y}h24v28z`} /><path fill={c[(r + 5) % 7]} d={`M30 ${y}v28h24z`} /></g>);
  }
  return <>
    <defs><clipPath id={clip}><path d="M7 247V38C8 20 18 8 30 1c12 7 22 19 23 37v209z" /></clipPath></defs>
    <g clipPath={`url(#${clip})`} stroke="#2b2430" strokeWidth="2.2">
      <path fill="#3d7f9c" d="M0 0h60v48H0z" />{cells}
      <path fill="#7a4f92" d="M30 0 6 48h48z" />
      {[0, 60, 120, 180, 240, 300].map((a, i) => <ellipse key={a} cx="30" cy="22" rx="4.5" ry="8" fill={i % 2 ? c[1] : c[5]} transform={`rotate(${a} 30 30)`} strokeWidth="1.2" />)}
      <circle cx="30" cy="30" r="4.5" fill="#fbe7a9" />
      <circle cx="30" cy="132" r="13" fill="#fbe7a9" /><path fill={c[0]} d="m30 121 3.5 7.5 7.5 3.5-7.5 3.5-3.5 7.5-3.5-7.5-7.5-3.5 7.5-3.5z" strokeWidth="1.3" />
    </g>
    <path fill="#fff" opacity=".16" d="M14 245V40c1-12 5-20 11-27L15 245z" />
    <path fill="none" stroke="#2b2430" strokeWidth="3.5" d="M7 248V38C8 20 18 8 30 1c12 7 22 19 23 37v210z" />
  </>;
}

function Pluma({ fill }) {
  return <>
    <defs><linearGradient id={fill} x2="0" y2="1"><stop stopColor="#5fb3b0" /><stop offset=".45" stopColor="#2d6f8c" /><stop offset="1" stopColor="#3b3f77" /></linearGradient></defs>
    <path fill={`url(#${fill})`} d="M36 0c14 16 20 44 18 76-1 22-3 44-9 64l-6-6 3 17c-3 10-6 18-10 25-9-9-17-24-21-42l8 2-10-14C5 88 8 34 36 0z" />
    <g stroke="#d8f1ea" strokeWidth=".9" opacity=".5" fill="none">
      {Array.from({ length: 13 }, (_, i) => { const y = 24 + i * 11; const w = Math.min(19, 7 + i * 2.3) - Math.max(0, i - 9) * 2.5; return <path key={y} d={`M31 ${y + 9}q-${w * .7}-1-${w}-9M32 ${y + 9}q${w * .7}-1 ${w}-9`} />; })}
    </g>
    <path fill="none" stroke="#d9c08d" strokeWidth="2.6" strokeLinecap="round" d="M36 3C29 60 30 130 31 212" />
    <path fill={GOLD} d="M25 205h12l1 16-7 27-7-27z" /><path stroke="#6e4d1d" strokeWidth="1.2" d="M31 246v-20" /><circle cx="31" cy="224" r="2" fill="#6e4d1d" />
  </>;
}

function Te() {
  return <>
    <path fill="none" stroke="#c9b9a4" strokeWidth="2.2" strokeLinecap="round" d="M22 13c-4-4 3-6 0-11M31 13c-4-4 3-6 0-11M40 13c-4-4 3-6 0-11" />
    <path fill="none" stroke="#b98d68" strokeWidth="6" d="M47 21c10-2 10 13-3 13" /><path fill="none" stroke="#f7ecda" strokeWidth="3.4" d="M47 21c10-2 10 13-3 13" /><path fill="#f7ecda" stroke="#b98d68" strokeWidth="1.3" d="M10 17h38c1 15-6 26-19 26S9 32 10 17z" />
    <ellipse cx="29" cy="18" rx="17" ry="3" fill="#a5602f" /><path fill="none" stroke="#c0606a" strokeWidth="1.6" d="M12 27c11 4 23 4 34 0" />
    <rect x="6" y="43" width="48" height="205" rx="7" fill="#8a3f4d" /><rect x="10" y="47" width="40" height="197" rx="5" fill="none" stroke="#efc9a4" strokeWidth="1.3" />
    <path fill="none" stroke="#f7ecda" strokeWidth="1.5" d="M30 43c-8 24 10 34 1 58-6 17 1 26-1 42" />
    <path fill="#f7ecda" d="M17 151l13-10 13 10v43H17z" /><circle cx="30" cy="151" r="2" fill="#8a3f4d" />
    <path fill="#c0606a" d="M30 184c-16-10-9-23 0-15 9-8 16 5 0 15z" />
    {[[19, 70], [42, 88], [18, 116], [43, 128], [20, 216], [40, 224], [30, 209]].map(([x, y]) => <g key={y} fill="#efc9a4"><path d={`M${x} ${y}c-6-2-7-7-5-10 5 1 7 5 5 10z`} /><path d={`M${x} ${y}c6-2 7-7 5-10-5 1-7 5-5 10z`} opacity=".7" /></g>)}
  </>;
}

function Vela({ fill }) {
  return <>
    <defs><radialGradient id={fill}><stop stopColor="#ffe9a8" stopOpacity=".95" /><stop offset="1" stopColor="#ffc65c" stopOpacity="0" /></radialGradient></defs>
    <circle cx="30" cy="21" r="28" fill={`url(#${fill})`} />
    <path fill="#ef8d32" d="M30 1c10 13 13 19 13 26 0 8-6 13-13 13s-13-5-13-13C17 20 24 15 30 1z" /><path fill="#ffe28a" d="M30 15c5 7 7 10 7 15 0 5-3 8-7 8s-7-3-7-8c0-5 4-8 7-15z" />
    <path stroke="#3b2a22" strokeWidth="2.2" strokeLinecap="round" d="M30 47V34" />
    <path fill="#f6ead2" stroke="#cdb185" strokeWidth="1.4" d="M13 50q17-9 34 0v160H13z" /><path fill="#e3cfab" d="M39 47q5 1 8 3v160h-8z" />
    <path fill="#fffaf0" d="M13 50q17-9 34 0v22c0 7-6 7-6 0v-5c0-6-6-5-6 1v34c0 8-7 8-7 0V74c0-6-6-6-6 0v12c0 7-9 7-9 0z" />
    <g fill="none" stroke={GOLD} strokeWidth="1.5"><path d="M13 128h34M13 178h34" /></g>{star(30, 153, 13)}{star(20, 138, 3)}{star(40, 168, 3)}
    <path fill="#7b4a2c" d="M9 208h42l-4 16H13z" /><path fill="#a86d3e" d="M5 224h50v8q-25 16-50 0z" /><path fill={GOLD} d="M9 208h42v4H9z" />
  </>;
}

function Club({ id, name }) {
  const seed = Number(id.slice(5)) || 0;
  const [dark, light] = CLUB_COLORS[seed % CLUB_COLORS.length];
  const text = name.length > 24 ? `${name.slice(0, 23).trim()}…` : name;
  return <>
    <g fill="#cfe6df" stroke={GOLD} strokeWidth="1.3"><ellipse cx="15" cy="14" rx="14" ry="5" transform="rotate(16 15 14)" /><ellipse cx="45" cy="14" rx="14" ry="5" transform="rotate(-16 45 14)" />
      <ellipse cx="17" cy="25" rx="12" ry="4.2" transform="rotate(-14 17 25)" /><ellipse cx="43" cy="25" rx="12" ry="4.2" transform="rotate(14 43 25)" /></g>
    <circle cx="30" cy="8" r="5" fill={GOLD} /><path stroke={GOLD} strokeWidth="4.5" strokeLinecap="round" d="M30 12v40" />
    <path fill={dark} d="M6 48q24-13 48 0v200l-24-15-24 15z" />
    <path fill="none" stroke={GOLD} strokeWidth="1.5" d="M10.5 51q19.5-9 39 0v189.5L30 228l-19.5 12.5z" />
    <path fill={light} d="M15 66h30v146H15z" rx="3" /><g>{star(30, 57, 6)}{star(30, 220, 5)}</g>
    <text x="139" y="-30" transform="rotate(90)" textAnchor="middle" dominantBaseline="central" fill="#fff6e4" fontFamily="Fraunces, Georgia, serif" fontWeight="600"
      fontSize={text.length > 16 ? 11.5 : 15} {...(text.length > 12 ? { textLength: 134, lengthAdjust: "spacingAndGlyphs" } : {})}>{text}</text>
  </>;
}

const ART = { clasico: Clasico, gato: Gato, herbario: Herbario, torre: Torre, luna: Luna, vidriera: Vidriera, pluma: Pluma, te: Te, vela: Vela };

export default function BookmarkArt({ bookmark, className = "" }) {
  const uid = useId().replace(/[^a-z0-9]/gi, "");
  const id = String(bookmark?.id || "clasico");
  const Art = id.startsWith("club:") ? Club : ART[id] || Clasico;
  return (
    <svg className={`bookmark-art ${className}`} viewBox="0 0 60 250" aria-hidden="true" focusable="false">
      <Art id={id} name={String(bookmark?.name || "")} fill={`bm-f-${uid}`} clip={`bm-c-${uid}`} />
    </svg>
  );
}
