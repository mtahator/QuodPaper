// Made-up papers for measuring: as many as asked for, always the same ones, and nobody's.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

// Methods with several names, so that the papers have something in common under different words.
const METHODS = [
  ["principal component analysis", "proper orthogonal decomposition", "empirical orthogonal functions"],
  ["finite element method", "finite element analysis"],
  ["boundary element method", "boundary integral method"],
  ["random forest", "random forests"],
  ["Kalman filter", "extended Kalman filter"],
  ["Monte Carlo simulation", "Monte Carlo method"],
  ["support vector machine", "support vector machines"],
  ["Gaussian process regression", "kriging"],
  ["gradient descent", "stochastic gradient descent"],
  ["Markov chain Monte Carlo", "Metropolis-Hastings algorithm"],
  ["k-means clustering", "Lloyd's algorithm"],
  ["genetic algorithm", "genetic algorithms"],
];
const THINGS = "building pump turbine membrane battery catalyst sensor aquifer glacier vaccine enzyme alloy bridge pipeline forest harvest reactor antenna lens river".split(" ");
const WORDS = "steady pressure measured sample across the winter season and compared with a reference case where flow remained uniform while temperature changed slowly between both walls of each section so that losses could be separated from storage effects over several days under controlled load".split(" ");

/** Numbers that look random and are the same in every run. */
function dice(seed) {
  let x = (seed * 2654435761 + 1) >>> 0;
  return (n) => {
    x = (Math.imul(x, 1664525) + 1013904223) >>> 0;
    return Math.floor((x / 4294967296) * n);
  };
}

/** The text of paper `n`: its title and `[heading, paragraphs]`. */
export function madeUpText(n) {
  const roll = dice(n + 1);
  const thing = THINGS[n % THINGS.length];
  const uses = [n, n + 1 + (n % 5), n + 7].map((i) => METHODS[i % METHODS.length]);
  const say = (m) => m[roll(m.length)];
  const words = (k) => Array.from({ length: k }, () => WORDS[roll(WORDS.length)]).join(" ");
  const paragraph = () => {
    const m = uses[roll(uses.length)];
    const s = [
      `We apply ${say(m)} to the ${thing} data of site ${n + 1}.`,
      `The ${words(14)}.`,
      `With ${say(m)} the error fell from ${10 + roll(20)}.${roll(10)} to ${1 + roll(8)}.${roll(10)} percent.`,
      `Here the ${words(18)}.`,
      `This ${words(12)}.`,
    ];
    return s.join(" ");
  };
  const part = (heading, k) => [heading, Array.from({ length: k }, paragraph)];
  return {
    title: `A study of ${thing} number ${n + 1} with ${uses[0][0]}`,
    parts: [part("Abstract", 1), part("1 Introduction", 4), part("2 Methods", 6), part("3 Results", 7), part("4 Discussion", 5), part("5 Conclusion", 2)],
  };
}

/** Lines of at most `width` characters. */
function lines(text, width) {
  const out = [""];
  for (const w of text.split(" ")) {
    if (out.at(-1) && out.at(-1).length + w.length + 1 > width) out.push("");
    out[out.length - 1] += (out.at(-1) ? " " : "") + w;
  }
  return out;
}

/** Pages of text commands as a PDF file. */
function pdfOf(pages) {
  const objects = ["<< /Type /Catalog /Pages 2 0 R >>", null, "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>", "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Bold >>"];
  const kids = [];
  for (const p of pages) {
    const text = p.join("\n");
    objects.push(`<< /Length ${text.length} >>\nstream\n${text}\nendstream`);
    objects.push(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents ${objects.length} 0 R >>`);
    kids.push(`${objects.length} 0 R`);
  }
  objects[1] = `<< /Type /Pages /Kids [${kids.join(" ")}] /Count ${kids.length} >>`;
  let pdf = "%PDF-1.4\n";
  const at = objects.map((o, i) => {
    const here = pdf.length;
    pdf += `${i + 1} 0 obj\n${o}\nendobj\n`;
    return here;
  });
  const table = pdf.length;
  pdf += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${at.map((a) => `${String(a).padStart(10, "0")} 00000 n \n`).join("")}trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${table}\n%%EOF\n`;
  return Buffer.from(pdf, "latin1");
}
/** Pages full of small print, about 2300 words on each, as the pages with the slowest text are. */
export function densePdf(pages = 40) {
  const roll = dice(97);
  return pdfOf(
    Array.from({ length: pages }, () =>
      Array.from({ length: 100 }, (_, i) => {
        const text = Array.from({ length: 30 }, () => WORDS[roll(WORDS.length)]).join(" ").slice(0, 150);
        return `BT /F1 6 Tf 40 ${750 - i * 7} Td (${text}) Tj ET`;
      }),
    ),
  );
}

/** Paper `n` as a PDF with real text. */
export function madeUpPdf(n) {
  const { title, parts } = madeUpText(n);
  const pages = [[]];
  let y = 740;
  const put = (text, size, font, gap) => {
    if (y < 70) {
      pages.push([]);
      y = 740;
    }
    pages.at(-1).push(`BT /${font} ${size} Tf 72 ${y} Td (${text.replace(/[\\()]/g, "\\$&")}) Tj ET`);
    y -= gap;
  };
  for (const l of lines(title, 52)) put(l, 17, "F2", 22);
  y -= 10;
  put(`Ada Example and Ben Sample ${n + 1}`, 11, "F1", 28);
  for (const [heading, paragraphs] of parts) {
    y -= 8;
    put(heading, 13, "F2", 20);
    for (const p of paragraphs) {
      for (const l of lines(p, 88)) put(l, 10, "F1", 13);
      y -= 7;
    }
  }
  return pdfOf(pages);
}

/** Write papers 0 to `n` - 1 into a folder; their paths. */
export function madeUpPapers(folder, n) {
  mkdirSync(folder, { recursive: true });
  return Array.from({ length: n }, (_, i) => {
    const path = join(folder, `made-up-${String(i + 1).padStart(3, "0")}.pdf`);
    writeFileSync(path, madeUpPdf(i));
    return path;
  });
}
