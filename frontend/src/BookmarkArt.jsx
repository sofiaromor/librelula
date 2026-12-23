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

const Card = ({ fill, line, y = 42 }) => <>
  <rect x="6" y={y} width="48" height={248 - y} rx="7" fill={fill} />
  <rect x="10" y={y + 4} width="40" height={240 - y} rx="5" fill="none" stroke={line} strokeWidth="1.3" />
</>;

function Buho() {
  return <>
    <Card fill="#3b3558" line="#b9a5d6" />
    <circle cx="30" cy="86" r="17" fill="#f3dc9a" /><circle cx="37" cy="81" r="14" fill="#3b3558" />
    {star(18, 118, 4)}{star(43, 106, 3)}{star(44, 134, 5)}{star(19, 146, 3)}
    <path fill="none" stroke="#8b5a37" strokeWidth="5" strokeLinecap="round" d="M12 190h36M22 190c-2 14 4 20 2 36M39 190c3 10-2 16 2 24" />
    <g fill="#7fae6c"><ellipse cx="16" cy="183" rx="7" ry="3.5" transform="rotate(-25 16 183)" /><ellipse cx="45" cy="183" rx="6" ry="3" transform="rotate(30 45 183)" /><ellipse cx="29" cy="222" rx="6" ry="3" transform="rotate(-35 29 222)" /></g>
    <path fill="#8a5f3c" d="M8 3c5 1 9 3 12 6 6-3 14-3 20 0 3-3 7-5 12-6 0 9 1 15 1 22 0 13-10 21-23 21S7 38 7 25C7 18 8 12 8 3z" />
    <circle cx="19.5" cy="22" r="10.5" fill="#f4e3c4" /><circle cx="40.5" cy="22" r="10.5" fill="#f4e3c4" />
    <circle cx="20" cy="22" r="6.5" fill="#e6a02f" /><circle cx="40" cy="22" r="6.5" fill="#e6a02f" /><circle cx="20" cy="22" r="3.6" fill="#241b17" /><circle cx="40" cy="22" r="3.6" fill="#241b17" />
    <circle cx="21.5" cy="20.5" r="1.2" fill="#fff" /><circle cx="41.5" cy="20.5" r="1.2" fill="#fff" /><path fill="#e07b39" d="m26 27 4 9 4-9z" />
    <path fill="none" stroke="#f4e3c4" strokeWidth="1.3" strokeLinecap="round" d="M23 40q2 3 4 0 2 3 4 0 2 3 4 0" />
  </>;
}

function Faro({ fill }) {
  return <>
    <defs><linearGradient id={fill}><stop stopColor="#ffe9a8" stopOpacity="0" /><stop offset=".5" stopColor="#ffd873" stopOpacity=".95" /><stop offset="1" stopColor="#ffe9a8" stopOpacity="0" /></linearGradient></defs>
    <path fill={`url(#${fill})`} d="M-6 10 30 21l36-11v26L30 25-6 36z" />
    <path fill="#a83e3b" d="M17 14 30 1l13 13z" /><rect x="20" y="14" width="20" height="18" fill="#ffe28a" stroke="#4a3a35" strokeWidth="2" /><path stroke="#4a3a35" strokeWidth="1.3" d="M26.5 14v18M33.5 14v18" />
    <rect x="14" y="32" width="32" height="6" rx="1.5" fill="#4a3a35" />
    <path fill="#f8efe0" stroke="#cdb99d" d="M18 38h24l7 180H11z" />
    <g fill="#c14f48"><path d="M17 66h26l1.2 32H15.8zM14.7 130h30.6l1.2 32H13.5zM12.3 194h35.4l.9 24H11.4z" /></g>
    <g fill="#4a5f78"><path d="M26 58v-7a4 4 0 0 1 8 0v7zM26 122v-9a4 4 0 0 1 8 0v9zM26 186v-9a4 4 0 0 1 8 0v9z" /></g>
    <path fill="#6f655c" d="M3 226q8-14 20-10 10-7 18 0 12-2 16 10z" />
    <path fill="#3f7f9b" d="M2 224q7-7 14 0t14 0 14 0 14 0v18q0 6-6 6H8q-6 0-6-6z" /><path fill="none" stroke="#d6eef2" strokeWidth="1.8" d="M5 235q6-5 12 0t12 0 12 0 12 0" />
  </>;
}

function Ballena() {
  return <>
    <Card fill="#1f4d68" line="#8cc4d4" />
    <path fill="none" stroke="#5aa7c2" strokeWidth="3" strokeLinecap="round" d="M30 25C30 12 24 5 15 7c-6 2-6 9-1 9M30 25C30 12 36 5 45 7c6 2 6 9 1 9" />
    <path fill="none" stroke="#5aa7c2" strokeWidth="3" strokeLinecap="round" d="M30 44V14" />
    <path fill="none" stroke="#8cc4d4" strokeWidth="1.5" opacity=".7" d="M11 58q5-5 9.5 0t9.5 0 9.5 0 9.5 0" />
    <path fill="#8fc0d3" d="M30 68c13 0 18 14 17 36-1 25-6 44-13 60l-1 14c8 0 13 5 15 13-7 2-13 1-18-5-5 6-11 7-18 5 2-8 7-13 15-13l-1-14c-7-16-12-35-13-60-1-22 4-36 17-36z" />
    <path fill="#e9f3f2" d="M30 71c8 0 11 9 11 25 0 20-5 36-11 48-6-12-11-28-11-48 0-16 3-25 11-25z" />
    <path fill="none" stroke="#a9cdd6" strokeWidth="1.3" d="M25 78v48M30 75v58M35 78v48" /><circle cx="15.5" cy="98" r="2" fill="#17303f" /><circle cx="44.5" cy="98" r="2" fill="#17303f" />
    <path fill="#75aac0" d="M13 112c-4 6-5 14-2 22 5-3 7-8 7-13zM47 112c4 6 5 14 2 22-5-3-7-8-7-13z" />
    <g fill="none" stroke="#8cc4d4" strokeWidth="1.3"><circle cx="19" cy="210" r="4" /><circle cx="39" cy="217" r="5.5" /><circle cx="28" cy="231" r="3" /><circle cx="43" cy="201" r="2" /></g>
  </>;
}

function Dragon() {
  return <>
    <Card fill="#4a2440" line={GOLD} />
    <path fill="none" stroke="#2f7d62" strokeWidth="15" strokeLinecap="round" d="M30 40c-2 20-16 26-13 44 3 16 26 14 26 34 0 18-25 17-26 36-1 16 18 18 20 32" />
    <path fill="none" stroke="#a8d58c" strokeWidth="4.5" strokeLinecap="round" strokeDasharray="1 7" d="M30 44c-2 18-15 24-12 40 3 14 25 14 25 34 0 18-25 17-26 36-1 15 17 17 20 30" />
    <path fill="none" stroke="#2f7d62" strokeWidth="7" strokeLinecap="round" d="M37 186c3 16-8 22-13 31" /><path fill="#e07b39" d="m27 211-14 5 5 5-3 9 14-9z" />
    <g fill="#e6a93c"><path d="m9 72-7-5 3 11zM8 88l-8 1 8 7zM50 106l9-3-6 11zM51 124l8 4-10 5zM9 146l-9-2 6 10zM10 162l-8 4 10 5z" /></g>
    <path fill="#e07b39" d="M13 17C5 13 3 6 5 0c5 4 10 6 14 9zM47 17c8-4 10-11 8-17-5 4-10 6-14 9z" />
    <path fill="#2f7d62" d="M30 6c12 0 19 7 18 17-1 7-6 9-8 14-1 6-5 9-10 9s-9-3-10-9c-2-5-7-7-8-14C11 13 18 6 30 6z" /><path fill="#a8d58c" d="M30 28c5 0 8 4 8 9s-3 8-8 8-8-3-8-8 3-9 8-9z" />
    <path fill="#f6d25a" d="M15 19q6-3 10 4-7 3-10-4zM45 19q-6-3-10 4 7 3 10-4z" /><path stroke="#241b17" strokeWidth="1.8" d="M20.5 18.5v5M39.5 18.5v5" /><circle cx="26.5" cy="35" r="1.5" fill="#1d4a3b" /><circle cx="33.5" cy="35" r="1.5" fill="#1d4a3b" />
    {star(43, 82, 4)}{star(17, 118, 3)}{star(45, 160, 4)}{star(42, 228, 4)}
  </>;
}

function Lupa() {
  return <>
    <path fill="#6b4630" d="M14 26C14 9 20 3 30 3s16 6 16 23z" /><path fill="#4b2f20" d="M13 21h34v6H13z" /><path fill="#7d5439" d="M2 28q28-9 56 0-6 9-28 9T2 28z" />
    <Card fill="#2f3a3d" line="#c9a86a" y={38} />
    <path fill="#e8dcc2" d="M15 52h30v44H15z" transform="rotate(-4 30 74)" /><path fill="none" stroke="#8b7d66" strokeWidth="1.3" d="m19 60 21-1.5M19 66l22-1.5M20 72l14-1M20 86l17-1.2" /><path fill="#a83e3b" d="m20 76 20-1.4.3 4.6-20 1.4z" />
    <path stroke="#8b5a37" strokeWidth="9" strokeLinecap="round" d="M30 160v38" /><path stroke={GOLD} strokeWidth="5" d="M30 148v14" />
    <circle cx="30" cy="130" r="18" fill="#bfe0de" stroke={GOLD} strokeWidth="4" /><path fill="none" stroke="#fff" strokeWidth="2.5" strokeLinecap="round" d="M19 128q2-8 9-10" />
    <g fill="none" stroke="#5b7f82" strokeWidth="1.4"><path d="M24 139q-3-12 6-13 9 1 6 13M27.5 140q-2-9 2.5-9.5 4.5.5 2.5 9.5M30 135v6" /></g>
    <g fill="#c9a86a"><ellipse cx="21" cy="216" rx="4" ry="6" /><ellipse cx="21" cy="226" rx="2.8" ry="2.5" /><ellipse cx="39" cy="222" rx="4" ry="6" /><ellipse cx="39" cy="232" rx="2.8" ry="2.5" /></g>
  </>;
}

function Rosa() {
  return <>
    <path fill="#5d9158" d="M17 30c-9 0-14 4-15 10 8 2 14 0 18-6zM43 30c9 0 14 4 15 10-8 2-14 0-18-6z" />
    <Card fill="#f0d3cc" line="#b5505c" />
    <path fill="none" stroke="#4f7d4b" strokeWidth="4" strokeLinecap="round" d="M30 40c-3 34 7 60 0 98s2 54 0 84" />
    <g fill="#5d9158"><path d="M29 86C15 87 11 78 12 68c11 0 17 7 17 18zM32 112c13 1 17-8 16-18-10 0-16 7-16 18zM30 150c-14 1-18-8-17-18 11 0 17 7 17 18zM30 184c14 1 18-8 17-18-11 0-17 7-17 18z" /></g>
    <path fill="#4f7d4b" d="m31 98 6-2-5 7zM29 126l-6-3 5 8zM31 164l-6-2 5 7z" />
    <path fill="#b5505c" d="M30 214c-6-9-18-4-14 6 3 6 9 9 14 15 5-6 11-9 14-15 4-10-8-15-14-6z" />
    <path fill="#c23f50" d="M30 2c5-3 10-1 12 3 7 0 10 6 8 12 3 7-1 13-6 15-3 8-9 11-14 11s-11-3-14-11c-5-2-9-8-6-15-2-6 1-12 8-12 2-4 7-6 12-3z" />
    <path fill="#dc6470" d="M30 8c9 0 14 6 14 13s-6 14-14 14-14-7-14-14S21 8 30 8z" /><path fill="none" stroke="#8f2a3b" strokeWidth="1.9" strokeLinecap="round" d="M30 22c-3-3-7 1-4 5 4 4 11 1 11-5 0-8-11-10-15-3-4 8 2 15 10 14M42 14c4 5 4 12 0 17M18 12c4-5 11-6 16-4" />
  </>;
}

function Cohete() {
  return <>
    <Card fill="#1d2547" line="#6f7fc4" />
    <circle cx="44" cy="76" r="13" fill="#e2795a" /><path fill="#c25f49" d="M33 70q10 5 22-1l1.5 4q-12 6-24 1.5z" /><ellipse cx="44" cy="76" rx="20" ry="4.5" fill="none" stroke="#f3dc9a" strokeWidth="2" transform="rotate(-20 44 76)" />
    <circle cx="17" cy="132" r="8" fill="#79b4c4" /><circle cx="14.5" cy="130" r="2" fill="#5793a6" /><circle cx="20" cy="135" r="1.5" fill="#5793a6" />
    <circle cx="42" cy="176" r="10" fill="#8060a0" /><path fill="none" stroke="#a88cc6" strokeWidth="2" d="M33 174q9 4 18-1M34 181q8 3 15-1" />
    {star(18, 96, 4)}{star(42, 112, 3)}{star(44, 142, 5)}{star(18, 164, 3)}{star(22, 202, 6)}{star(42, 218, 3)}{star(17, 230, 3)}
    <path fill="none" stroke="#fff" opacity=".35" strokeWidth="2" strokeDasharray="2 7" strokeLinecap="round" d="M30 66c-6 40 8 60 0 96s2 50 0 76" />
    <path fill="#ef8d32" d="M22 40h16c1 10-4 13-8 22-4-9-9-12-8-22z" /><path fill="#ffe28a" d="M26 40h8c0 6-2 8-4 13-2-5-4-7-4-13z" />
    <path fill="#c8483f" d="M19 24 9 36v9l12-5zM41 24l10 12v9l-12-5z" /><path fill="#f4ead9" stroke="#c9b9a4" d="M30 0c9 8 13 18 11 41H19C17 18 21 8 30 0z" /><path fill="#c8483f" d="M30 0c4 3.5 7 8 9 13H21c2-5 5-9.5 9-13z" />
    <circle cx="30" cy="23" r="6" fill="#79b4c4" stroke="#4a5f78" strokeWidth="2" />
  </>;
}

function Fantasma() {
  return <>
    <Card fill="#34303f" line="#8f86a8" />
    <path fill="#eeeaf4" stroke="#b7aecb" strokeWidth="1.3" d="M30 1c13 0 21 9 21 22 0 36-2 56 1 88 1 9-6 10-10 3-4 9-9 9-12 1-3 8-8 8-12-1-4 7-11 6-10-3 3-32 1-52 1-88C9 10 17 1 30 1z" />
    <ellipse cx="22" cy="20" rx="3.5" ry="5" fill="#34303f" /><ellipse cx="38" cy="20" rx="3.5" ry="5" fill="#34303f" /><ellipse cx="30" cy="31" rx="3" ry="4" fill="#34303f" /><circle cx="15" cy="28" r="2.5" fill="#e9b3bd" /><circle cx="45" cy="28" r="2.5" fill="#e9b3bd" />
    <path fill="#a94f4a" d="M14 62q8-4 16 1 8-5 16-1v24q-8-4-16 1-8-5-16-1z" /><path fill="#f8efe0" d="M16.5 62q7-3 13.5 1.5Q36.5 59 43.5 62v20q-7-3-13.5 1.5Q23.5 79 16.5 82z" /><path stroke="#a99c88" strokeWidth="1" d="M30 63v20M20 67l7 1M20 72l7 1M33 68l7-1M33 73l7-1" />
    <circle cx="13" cy="76" r="4" fill="#eeeaf4" stroke="#b7aecb" /><circle cx="47" cy="76" r="4" fill="#eeeaf4" stroke="#b7aecb" />
    <circle cx="30" cy="152" r="14" fill="#f3dc9a" /><path fill="#1f1c27" d="M12 160q8-9 14-1 4-6 8 0 6-8 14 1-7-1-10 4-3-4-8 2-5-6-8-2-3-5-10-4z" />
    <path fill="#1f1c27" d="M14 244v-44l6-9 6 9v10h6v-22l7-11 7 11v56z" /><g fill="#f3dc9a"><path d="M18 206h4v7h-4zM36 194h5v8h-5zM36 212h5v8h-5zM27 220h4v7h-4z" /></g>
  </>;
}

function Brujula() {
  return <>
    <Card fill="#e8d3a6" line="#8b5a37" />
    <circle cx="30" cy="5" r="4" fill="none" stroke="#a37a2c" strokeWidth="2.5" /><circle cx="30" cy="27" r="19" fill="#a37a2c" /><circle cx="30" cy="27" r="15.5" fill="#fbf3e0" />
    <path stroke="#8b5a37" strokeWidth="1.5" d="M30 13.5v3M30 37.5v3M16.5 27h3M40.5 27h3" /><path fill="#c14f48" d="m38 17-5 13-6-6z" /><path fill="#3f6f8a" d="m22 37 5-13 6 6z" /><circle cx="30" cy="27" r="2" fill="#4a3a35" />
    <path fill="#a9c08a" d="M10 78q9-8 18-2t10 14-9 12-19 2zM50 130q-12-3-17 6t4 16 13 3zM10 178q10-4 17 3t3 17-20 4z" />
    <path fill="none" stroke="#6f9db0" strokeWidth="1.5" d="M38 68q4-3 8 0M16 122q4-3 8 0M14 128q4-3 8 0M38 172q4-3 8 0M36 220q4-3 8 0" />
    <path fill="none" stroke="#a83e3b" strokeWidth="2.2" strokeDasharray="5 4.5" strokeLinecap="round" d="M20 88c26 4 28 20 14 32s-14 24 6 28 6 30-14 38-4 26 6 32" /><path stroke="#a83e3b" strokeWidth="3.5" strokeLinecap="round" d="m27 215 10 10m0-10-10 10" />
    <path fill="#8b7d66" d="m34 200 5-9 5 9zM39 204l5-8 5 8z" />
  </>;
}

function Corona() {
  return <>
    <path fill={GOLD} stroke="#a37a2c" strokeWidth="1.3" d="m7 40-4-28 13 12L30 3l14 21 13-12-4 28z" /><circle cx="30" cy="5" r="3.5" fill="#c14f48" /><circle cx="4" cy="12" r="3" fill="#3f7f9c" /><circle cx="56" cy="12" r="3" fill="#3f7f9c" />
    <path fill="#c14f48" d="m30 23 5 6-5 6-5-6z" /><circle cx="17" cy="32" r="2.5" fill="#4f9169" /><circle cx="43" cy="32" r="2.5" fill="#4f9169" />
    <path fill="#6b2740" d="M6 40h48v208l-12-11-12 11-12-11-12 11z" /><path fill="#f5ecdf" d="M6 40h48v13H6z" /><g fill="#2c2730"><path d="m14 43 2 6h-4zM26 45l2 6h-4zM38 43l2 6h-4zM48 45l2 6h-4z" /></g>
    <path fill="none" stroke={GOLD} strokeWidth="1.3" d="M10 57v178M50 57v178" />
    {[82, 126, 170].map((y, i) => <g key={y}><path fill="#8a3a55" stroke={GOLD} strokeWidth="1.2" d={`m30 ${y - 18} 14 18-14 18-14-18z`} /><text x="30" y={y + 1} fill="#f6d98c" fontFamily="Fraunces, Georgia, serif" fontSize="15" fontWeight="700" textAnchor="middle" dominantBaseline="central">{"I".repeat(i + 1)}</text></g>)}
    {star(30, 211, 9)}
  </>;
}

function Zorro() {
  return <>
    <Card fill="#3f6b57" line="#cfe0b8" />
    <path fill="#d9702f" d="M16 40c-4 34-4 62 4 84 5 12 16 12 21 0 7-22 7-50 3-84z" /><path fill="#f8ecd8" d="M23 44c-2 26-1 44 7 62 8-18 9-36 7-62z" />
    <path fill="#d9702f" d="M31 122c20 8 22 34 8 50-10 12-12 24-6 40-20-6-26-26-16-44 8-14 14-22 8-40z" /><path fill="#f8ecd8" d="M22 186c-4 12 0 22 11 26-5-12-4-22 1-31-3 5-8 7-12 5z" />
    <path fill="#d9702f" d="M8 0c7 2 12 6 15 11 5-1 9-1 14 0 3-5 8-9 15-11 2 10 1 17-1 23-2 11-12 17-21 23C21 40 11 34 9 23 7 17 6 10 8 0z" /><path fill="#4a2a20" d="M11 4c4 2 7 5 9 8l-7 7c-2-5-3-10-2-15zM49 4c-4 2-7 5-9 8l7 7c2-5 3-10 2-15z" />
    <path fill="#f8ecd8" d="M9 24c8-1 15 3 21 15 6-12 13-16 21-15-3 10-12 16-21 22-9-6-18-12-21-22z" /><ellipse cx="21" cy="22" rx="2.5" ry="3.2" fill="#241b17" /><ellipse cx="39" cy="22" rx="2.5" ry="3.2" fill="#241b17" /><ellipse cx="30" cy="43" rx="3.5" ry="2.8" fill="#241b17" />
    <g fill="#cfe0b8"><path d="M14 226c0-7 4-10 8-11 1 6-2 11-8 11zM46 232c0-7-4-10-8-11-1 6 2 11 8 11z" /></g><g fill="#c14f48"><circle cx="14" cy="146" r="3" /><circle cx="12" cy="153" r="3" /></g>
  </>;
}

function Constelacion({ fill }) {
  const points = [[18, 70], [41, 88], [24, 112], [44, 134], [30, 158], [16, 182], [40, 200], [28, 226]];
  return <>
    <defs><linearGradient id={fill} x2="0" y2="1"><stop stopColor="#16323f" /><stop offset="1" stopColor="#255f63" /></linearGradient></defs>
    <path fill={`url(#${fill})`} d="M13 42h34q7 0 7 7v199l-24-14-24 14V49q0-7 7-7z" /><path fill="none" stroke={GOLD} strokeWidth="1.3" d="M14 46h32q4 0 4 4v191l-20-11.5L10 241V50q0-4 4-4z" />
    <path fill="none" stroke="#e9dcae" strokeWidth="1.2" opacity=".75" d={`M${points.map((point) => point.join(" ")).join("L")}`} />
    {points.map(([x, y], i) => star(x, y, i % 3 ? 5 : 8, "#ffe9ae"))}
    <g fill="#fff" opacity=".6">{[[36, 66], [14, 94], [34, 104], [16, 134], [44, 164], [26, 196], [44, 218], [16, 212]].map(([x, y]) => <circle key={y} cx={x} cy={y} r="1" />)}</g>
    <path fill={GOLD} stroke="#a37a2c" strokeWidth="1.3" strokeLinejoin="round" d="m30 1 6.5 14 15.5 2-11.5 10.5L43.5 43 30 35.5 16.5 43l3-15.5L8 17l15.5-2z" /><path fill="#fff" opacity=".35" d="m30 1 6.5 14L30 35.5z" />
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

const ART = { clasico: Clasico, gato: Gato, herbario: Herbario, torre: Torre, luna: Luna, vidriera: Vidriera, pluma: Pluma, te: Te, vela: Vela,
  buho: Buho, faro: Faro, ballena: Ballena, dragon: Dragon, lupa: Lupa, rosa: Rosa, cohete: Cohete, fantasma: Fantasma,
  brujula: Brujula, corona: Corona, zorro: Zorro, constelacion: Constelacion };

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
