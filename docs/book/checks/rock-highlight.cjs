const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { execFileSync } = require("node:child_process");

const repoRoot = path.resolve(__dirname, "../../..");
const grammarRoot = path.join(repoRoot, "docs/book/.deps/tree-sitter-rock");
const queryPath = path.join(grammarRoot, "queries/highlights.scm");
const localsPath = path.join(grammarRoot, "queries/locals.scm");

// Only Markdown fence boundaries are scanned here; Rock tokens come from the AST query.
function rockFences(markdown) {
    const blocks = [];
    let fence;
    for (const match of markdown.matchAll(/[^\n]*(?:\n|$)/g)) {
        const line = match[0];
        if (!line) continue;
        const text = line.replace(/\r?\n$/, "");
        if (!fence) {
            const opening = text.match(/^( {0,3})(`{3,}|~{3,})([^\r\n]*)$/);
            if (!opening || (opening[2][0] === "`" && opening[3].includes("`"))) continue;
            fence = {
                start: match.index,
                bodyStart: match.index + line.length,
                delimiter: opening[2],
                rock: /^(?:rock|rk)(?:[\s,]|$)/.test(opening[3].trim()),
            };
        } else {
            const closing = text.match(/^ {0,3}(`{3,}|~{3,})[ \t]*$/);
            if (!closing || closing[1][0] !== fence.delimiter[0] || closing[1].length < fence.delimiter.length) continue;
            if (fence.rock) {
                blocks.push({
                    start: fence.start,
                    end: match.index + line.length,
                    source: markdown.slice(fence.bodyStart, match.index),
                });
            }
            fence = undefined;
        }
    }
    if (fence?.rock) {
        blocks.push({ start: fence.start, end: markdown.length, source: markdown.slice(fence.bodyStart) });
    }
    return blocks;
}

function htmlSource(html) {
    return html.replace(/<[^>]*>/g, "").replace(/&(#x[\da-f]+|#\d+|amp|lt|gt|quot|apos);/gi, (_, entity) => {
        if (entity[0] === "#") {
            return String.fromCodePoint(entity[1].toLowerCase() === "x"
                ? parseInt(entity.slice(2), 16) : parseInt(entity.slice(1), 10));
        }
        return { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" }[entity];
    });
}

function escapeHtml(text) {
    return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

// Source ranges of `//` comments, skipping string and char literals.
function commentRanges(source) {
    const ranges = [];
    for (let i = 0; i < source.length; i++) {
        const char = source[i];
        if (char === '"') {
            for (i++; i < source.length && source[i] !== '"'; i++) if (source[i] === "\\") i++;
        } else if (char === "'") {
            const literal = /^'(?:\\.|[^'\\\n])'/.exec(source.slice(i, i + 12));
            if (literal) i += literal[0].length - 1;
        } else if (char === "/" && source[i + 1] === "/") {
            let end = source.indexOf("\n", i);
            if (end === -1) end = source.length;
            if (source[end - 1] === "\r") end--;
            ranges.push([i, end]);
            i = end;
        }
    }
    return ranges;
}

// The grammar misses some comments (and the CLI may color words inside them), so
// every comment is rendered as one plain span, closing and reopening token spans around it.
function isolateComments(html, source) {
    const ranges = commentRanges(source);
    if (!ranges.length) return html;
    const tokens = html.match(/<[^>]*>|&[^;]+;|[^<&]/gu);
    const open = [];
    let out = "";
    let offset = 0;
    let range = 0;
    let inside = false;
    for (const token of tokens) {
        if (!inside && range < ranges.length && offset === ranges[range][0] && token[0] !== "<") {
            out += "</span>".repeat(open.length) + `<span class='comment'>${escapeHtml(source.slice(...ranges[range]))}`;
            inside = true;
        }
        if (token[0] === "<") {
            if (token.startsWith("</")) open.pop();
            else if (!token.endsWith("/>")) open.push(token);
            if (!inside) out += token;
            continue;
        }
        offset += htmlSource(token).length;
        if (inside) {
            if (offset >= ranges[range][1]) {
                out += "</span>" + open.join("");
                inside = false;
                range++;
            }
            continue;
        }
        out += token;
    }
    if (inside) out += "</span>" + open.join("");
    return out;
}

function addIndentGuides(html, source) {
    const depths = source.split(/\r?\n/).map((line) => {
        const indent = line.match(/^[ \t]*/)[0];
        if (indent.length === line.length) return null;
        let columns = 0;
        for (const char of indent) columns += char === "\t" ? 4 - columns % 4 : 1;
        return Math.floor(columns / 4);
    });

    // Continue only the indentation shared by both sides of a blank run.
    for (let start = 0; start < depths.length;) {
        if (depths[start] !== null) {
            start++;
            continue;
        }
        let end = start + 1;
        while (depths[end] === null) end++;
        depths.fill(Math.min(depths[start - 1] ?? 0, depths[end] ?? 0), start, end);
        start = end;
    }

    // Empty markers leave the highlighted spans and all source whitespace intact.
    return html.split("\n").map((line, index) => {
        const depth = depths[index];
        return depth ? `<span class="rock-indent" aria-hidden="true" style="--rock-indent-depth:${depth}"></span>${line}` : line;
    }).join("\n");
}

function highlightSources(sources) {
    if (!sources.length) return [];
    for (const file of [queryPath, localsPath]) {
        if (!fs.existsSync(file)) throw new Error(`Missing Rock AST highlight query: ${file}. Run \`node checks/fetch-grammar.cjs\` from book (or \`node book/checks/fetch-grammar.cjs\` from the repository root) before building or serving the book.`);
    }
    const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "rock-book-"));
    try {
        // The CLI's default theme collapses custom captures (operator.assignment -> operator).
        // Register query capture names verbatim; CSS, not this temporary theme, owns colors.
        const captures = [...fs.readFileSync(queryPath, "utf8").matchAll(/"(?:\\.|[^"\\])*"|;[^\n]*|@([\w.-]+)/g)]
            .filter((match) => match[1]).map((match) => [match[1], null]);
        const configPath = path.join(temporary, "config.json");
        fs.writeFileSync(configPath, JSON.stringify({ "parser-directories": [path.dirname(grammarRoot)], theme: Object.fromEntries(captures) }));
        const highlighted = [];
        for (let offset = 0; offset < sources.length; offset += 64) {
            const batch = sources.slice(offset, offset + 64);
            const files = batch.map((source, index) => {
                const file = path.join(temporary, `${offset + index}.rk`);
                fs.writeFileSync(file, source);
                return file;
            });
            let output;
            try {
                // Keep highlights and locals in their declared roles in tree-sitter.json;
                // --query-paths overrides them with a custom highlight query.
                output = execFileSync("tree-sitter", [
                    "highlight", "--html", "--css-classes", "--scope", "source.rock",
                    "--config-path", configPath, "--", ...files,
                ], { cwd: grammarRoot, encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"] });
            } catch (error) {
                throw new Error(`Tree-sitter highlighting failed. Install tree-sitter-cli 0.26.9, run \`tree-sitter generate\` in ${grammarRoot}, and check ${queryPath}.\n${error.stderr || error.message}`);
            }
            // The book pins CLI 0.26 (tables); the extension pins 0.27 (pre/code).
            const tables = [...output.matchAll(/<table>([\s\S]*?)<\/table>/g)];
            const blocks = tables.length
                ? tables.map((table) => [...table[1].matchAll(/<td class=line>([\s\S]*?)<\/td>/g)].map((match) => match[1]).join(""))
                : [...output.matchAll(/<pre><code>([\s\S]*?)<\/code><\/pre>/g)].map((match) => match[1]);
            if (blocks.length !== batch.length) throw new Error("Unexpected tree-sitter HTML: expected one block per Rock snippet.");
            for (let index = 0; index < batch.length; index++) {
                let html = blocks[index];
                // Resolve only AST-captured value names, never type annotations.
                // Each fence has its own declarations, independent of source order.
                const variants = new Set([...html.matchAll(/<span class='constant variant definition'>([^<]*)<\/span>/g)]
                    .map((match) => match[1]));
                html = html.replace(/<span class='(constant variant definition|type variant_reference)'>([^<]*)<\/span>/g,
                    (_, role, name) => `<span class='${role === "constant variant definition" || variants.has(name)
                        ? "constant variant" : "type"}'>${name}</span>`);
                // Tree-sitter renders CRLF as LF; retain the author's line endings.
                const endings = batch[index].match(/\r?\n/g) || [];
                let line = 0;
                html = html.replace(/\r?\n/g, () => endings[line++] || "\n");
                // The CLI terminates the last rendered line even when the input does not.
                if (!batch[index].endsWith("\n") && htmlSource(html) === batch[index] + "\n") {
                    html = html.replace(/\n(?=(?:<\/span>)*$)/, "");
                }
                // CLI 0.27 omits the final line ending from its code block.
                const text = htmlSource(html);
                const tail = batch[index].slice(text.length);
                if (batch[index].startsWith(text) && /^(?:\r?\n)+$/.test(tail)) html += tail;
                if (htmlSource(html) !== batch[index]) throw new Error(`Tree-sitter changed source whitespace in Rock snippet ${offset + index + 1}.`);
                // `@name` in a body is a receiver field: color the name with its `@`.
                html = html.replace(/(<span class=(['"])variable builtin\2>@<\/span>)<span class=(['"])variable\3>/g,
                    "$1<span class='variable receiver-field'>");
                html = isolateComments(html, batch[index]);
                if (htmlSource(html) !== batch[index]) throw new Error(`Comment rendering changed the source of Rock snippet ${offset + index + 1}.`);
                highlighted.push(addIndentGuides(html, batch[index]));
            }
        }
        return highlighted;
    } finally {
        fs.rmSync(temporary, { recursive: true, force: true });
    }
}

function preprocess(context, book) {
    if (context.renderer !== "html") return book;
    const chapters = [];
    function visit(items) {
        for (const item of items) {
            if (!item.Chapter) continue;
            const chapter = item.Chapter;
            chapters.push({ chapter, blocks: rockFences(chapter.content) });
            visit(chapter.sub_items || []);
        }
    }
    // mdBook 0.5 renamed sections to items.
    visit(book.items ?? book.sections);
    const highlighted = highlightSources(chapters.flatMap(({ blocks }) => blocks.map(({ source }) => source)));
    let index = 0;
    for (const { chapter, blocks } of chapters) {
        let content = "";
        let position = 0;
        for (const block of blocks) {
            content += chapter.content.slice(position, block.start);
            content += `<pre><code class="language-rock nohighlight" data-rock-highlight="tree-sitter">${highlighted[index++]}</code></pre>\n\n`;
            position = block.end;
        }
        chapter.content = content + chapter.content.slice(position);
    }
    return book;
}

if (require.main === module) {
    if (process.argv[2] === "supports") process.exit(process.argv[3] === "html" ? 0 : 1);
    try {
        const [context, book] = JSON.parse(fs.readFileSync(0, "utf8"));
        process.stdout.write(JSON.stringify(preprocess(context, book)));
    } catch (error) {
        console.error(`rock-highlight: ${error.message}`);
        process.exitCode = 1;
    }
}

module.exports = { rockFences, htmlSource, highlightSources, preprocess };
