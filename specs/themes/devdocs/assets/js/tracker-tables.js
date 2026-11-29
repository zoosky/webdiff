// Feature f467: make the hand-written tracker tables easier to scan.
//
// partials/computed-summary.html.jinja loads this script only on pages
// with computed values: the trackers and the epics. It changes three
// things in the rendered content, and the text stays the same:
//
//   1. In a column with the header "Status", the leading status word of
//      each cell becomes a colored badge ("Superseded by f350" keeps
//      " by f350" as text after the badge).
//   2. A column that holds only whole numbers aligns right, and its zeros
//      show faint.
//   3. A paragraph that starts with a bold "Progress: a/b done" gets a
//      meter. Counts such as "3 in progress" or "2 proposed" after it
//      become segments of the meter. A bold "Total:" line gets the same
//      box without a meter.
//
// Without JavaScript the page reads as before. The colors come from
// css/tracker-summary.css through the data-state attribute.
(function () {
    "use strict";

    if (window.__devdocsTrackerTables) return;
    window.__devdocsTrackerTables = true;

    var SVG_NS = "http://www.w3.org/2000/svg";

    // Leading status words and their palette keys. The order matters:
    // "in progress" must match before a shorter word could.
    var STATUS_WORDS = [
        [/^in[ -]progress\b/i, "in_progress"],
        [/^not started\b/i, "open"],
        [/^(done|complete|completed|implemented|shipped)\b/i, "done"],
        [/^resolved\b/i, "resolved"],
        [/^(open|rework)\b/i, "open"],
        [/^proposed\b/i, "proposed"],
        [/^drafts?\b/i, "draft"],
        [/^superseded\b/i, "superseded"],
        [/^historical\b/i, "historical"],
        [/^reference\b/i, "reference"],
        [/^research\b/i, "research"]
    ];

    function statusOf(text) {
        for (var i = 0; i < STATUS_WORDS.length; i++) {
            var m = text.match(STATUS_WORDS[i][0]);
            if (m) return { word: m[0], key: STATUS_WORDS[i][1] };
        }
        return null;
    }

    // Wrap the leading status word of a cell in a badge. Only a cell that
    // starts with plain text is changed; a cell that starts with a link or
    // other markup stays as it is.
    function badgeCell(cell) {
        var node = cell.firstChild;
        while (node && node.nodeType === 3 && !node.nodeValue.trim()) {
            node = node.nextSibling;
        }
        if (!node || node.nodeType !== 3) return;
        var text = node.nodeValue.replace(/^\s+/, "");
        var status = statusOf(text);
        if (!status) return;
        var badge = document.createElement("span");
        badge.className = "status-badge";
        badge.setAttribute("data-state", status.key);
        badge.textContent = status.word;
        cell.insertBefore(badge, node);
        var rest = text.slice(status.word.length);
        if (rest) node.nodeValue = rest;
        else cell.removeChild(node);
    }

    function enhanceTable(table) {
        var head = table.tHead && table.tHead.rows[0];
        var body = table.tBodies[0];
        if (!head || !body) return;
        var rows = Array.prototype.slice.call(body.rows);
        Array.prototype.forEach.call(head.cells, function (th, i) {
            var cells = rows
                .map(function (row) { return row.cells[i]; })
                .filter(Boolean);
            if (!cells.length) return;
            if (th.textContent.trim().toLowerCase() === "status") {
                cells.forEach(badgeCell);
                return;
            }
            var numeric = cells.every(function (cell) {
                return /^\d+$/.test(cell.textContent.trim());
            });
            if (!numeric) return;
            th.classList.add("is-num");
            cells.forEach(function (cell) {
                cell.classList.add("is-num");
                if (cell.textContent.trim() === "0") cell.classList.add("is-zero");
            });
        });
    }

    // A stacked bar in the same SVG form as the Live counts panel.
    function stackedBar(segments, total) {
        var svg = document.createElementNS(SVG_NS, "svg");
        svg.setAttribute("class", "cv-bar");
        svg.setAttribute("viewBox", "0 0 " + total + " 1");
        svg.setAttribute("preserveAspectRatio", "none");
        var x = 0;
        segments.forEach(function (seg) {
            if (!seg.n) return;
            var rect = document.createElementNS(SVG_NS, "rect");
            rect.setAttribute("class", "cv-seg");
            rect.setAttribute("data-state", seg.key);
            rect.setAttribute("x", String(x));
            rect.setAttribute("y", "0");
            rect.setAttribute("width", String(seg.n));
            rect.setAttribute("height", "1");
            svg.appendChild(rect);
            x += seg.n;
        });
        return svg;
    }

    // Parse "Progress: 20/33 done, 3 proposed (f180 ...), 8 open, 2 drafts".
    // Text in parentheses is dropped first: it holds spec IDs and ranges,
    // not counts. When the parsed counts add up to more than the total, the
    // meter shows the done share only.
    function progressSegments(text) {
        var plain = text.replace(/\([^)]*\)/g, " ");
        var ratio = plain.match(/(\d+)\s*\/\s*(\d+)/);
        if (!ratio) return null;
        var done = parseInt(ratio[1], 10);
        var total = parseInt(ratio[2], 10);
        if (!total || done > total) return null;
        var rest = plain.slice(ratio.index + ratio[0].length);
        if (!/^\s*[^.;]*?\bdone\b/i.test(rest)) return null;
        var segments = [{ key: "done", n: done }];
        var sum = done;
        var re = /(\d+)\s+(in progress|open|proposed|superseded|drafts?)\b/gi;
        var m;
        while ((m = re.exec(rest))) {
            var key = statusOf(m[2]);
            var n = parseInt(m[1], 10);
            segments.push({ key: key ? key.key : "absent", n: n });
            sum += n;
        }
        if (sum > total) segments = [{ key: "done", n: done }];
        return { segments: segments, done: done, total: total };
    }

    function wrapContents(p) {
        var span = document.createElement("span");
        span.className = "tracker-line__text";
        while (p.firstChild) span.appendChild(p.firstChild);
        p.appendChild(span);
    }

    function enhanceLine(p) {
        var first = p.firstChild;
        if (!first || first.nodeName !== "STRONG") return;
        var lead = first.textContent.trim();
        if (/^total:/i.test(lead)) {
            wrapContents(p);
            p.classList.add("tracker-line");
            return;
        }
        if (!/^progress:/i.test(lead)) return;
        var parsed = progressSegments(p.textContent.replace(/\s+/g, " "));
        if (!parsed) return;
        wrapContents(p);
        p.classList.add("tracker-line");

        var meter = document.createElement("span");
        meter.className = "tracker-meter";
        meter.setAttribute("aria-hidden", "true");
        meter.appendChild(stackedBar(parsed.segments, parsed.total));
        var pct = document.createElement("span");
        pct.className = "tracker-meter__pct";
        pct.textContent = Math.round((parsed.done * 100) / parsed.total) + "%";
        meter.appendChild(pct);
        p.insertBefore(meter, p.firstChild);
    }

    function init() {
        var content = document.querySelector("article .content");
        if (!content) return;
        Array.prototype.forEach.call(content.querySelectorAll("table"), enhanceTable);
        Array.prototype.forEach.call(content.querySelectorAll(":scope > p"), enhanceLine);
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init);
    } else {
        init();
    }
})();
