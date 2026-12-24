// What the app asks of citeproc-js: the same calls as the plugin's src/csl.ts, with everything passed as JSON.

// QuickJS compares by character code. `collate` sorts as the plugin's JavaScript engine does.
String.prototype.localeCompare = function (other, lang, options) {
    return collate(String(this), String(other), String(lang || ""), !!options);
};

// A style calls its macros by name thousands of times, and citeproc-js goes through the whole style for each
// call. The macros are found once instead.
CSL.XmlJSON.prototype.getNodesByName = (function (search) {
    return function (tree, name, called, found) {
        if (name !== "macro" || !called || found || tree !== this.dataObj) {
            return search.call(this, tree, name, called, found);
        }
        if (!this.macros) this.macros = new Map();
        if (!this.macros.has(called)) this.macros.set(called, search.call(this, tree, name, called));
        return this.macros.get(called).slice();
    };
})(CSL.XmlJSON.prototype.getNodesByName);

// Where a style formats, a macro is built once and called. Where it sorts, citeproc-js writes each macro out
// again at every call: 200,000 steps and 300 MB for the Chicago style. Here it is built once there too.
(function () {
    var expand = CSL.expandMacro, targetOf = CSL.getMacroTarget, configure = CSL.configureMacro;
    var target;
    CSL.expandMacro = function (token, tokens) {
        var outer = target;
        target = tokens;
        expand.call(this, token, tokens);
        target = outer;
    };
    CSL.getMacroTarget = function (name) {
        if (!this.build.extension) return targetOf.call(this, name);
        var known = this.sort_macros || (this.sort_macros = {});
        var key = this.build.root + ":" + name, isNew = !known[key];
        var steps = known[key] || (known[key] = []);
        var call = new CSL.Token("text", CSL.SINGLETON);
        call.execs.push(function (state, Item, item) {
            for (var next = 0; next < steps.length;) next = CSL.tokenExec.call(state, steps[next], Item, item);
        });
        target.push(call);
        return isNew && steps;
    };
    CSL.configureMacro = function (steps) {
        if (this.build.extension) this.configureTokenList(steps);
        else configure.call(this, steps);
    };
})();

// Markdown is HTML with stars. A mark with a space inside it is not read, so the space goes out.
CSL.Output.Formats.markdown = (function () {
    var starred = function (star) {
        return function (state, text) {
            var parts = /^(\s*)([\s\S]*?)(\s*)$/.exec(text);
            return parts[2] ? parts[1] + star + parts[2] + star + parts[3] : text;
        };
    };
    return Object.assign({}, CSL.Output.Formats.html, {
        // An underscore inside a word is text, and an address must keep it as it is.
        text_escape: function (text) {
            return (text || "")
                .replace(/[\\*`\[\]<$]/g, "\\$&")
                .replace(/_/g, function (mark, at, all) {
                    var inWord = /[\p{L}\p{N}]/u.test(all[at - 1] || "") && /[\p{L}\p{N}]/u.test(all[at + 1] || "");
                    return inWord ? mark : "\\_";
                });
        },
        bibstart: "",
        bibend: "",
        "@font-style/italic": starred("*"),
        "@font-style/oblique": starred("*"),
        "@font-weight/bold": starred("**"),
        "@bibliography/entry": function (state, text) { return text; },
        "@display/block": function (state, text) { return " " + text; },
        "@display/left-margin": function (state, text) { return text + " "; },
        "@display/right-inline": function (state, text) { return text; },
        "@display/indent": function (state, text) { return " " + text; },
    });
})();

var bridge = (function () {
    var engine, items = {}, locales = {};
    var FORMATS = ["html", "text", "markdown"];
    var language = function (code) { return code.split("-")[0].toLowerCase(); };

    var system = {
        // The exact language, else another region of it, else US English.
        retrieveLocale: function (code) {
            if (locales[code]) return locales[code];
            var near = Object.keys(locales).filter(function (known) { return language(known) === language(code); });
            return locales[near[0]] || locales["en-US"];
        },
        // The engine may write on what it is given.
        retrieveItem: function (id) { return JSON.parse(items[id]); },
    };

    // Exactly these records, without the earlier ones, so that an edited note is read again.
    var use = function (records) {
        items = {};
        records.forEach(function (record) { items[record.id] = JSON.stringify(record); });
        engine.updateItems([]);
        engine.updateItems(Object.keys(items));
    };

    var inEach = function (write) {
        var out = {};
        FORMATS.forEach(function (format) {
            engine.setOutputFormat(format);
            out[format] = write(format);
        });
        return out;
    };

    var trimmed = function (text) { return text.trim(); };

    return {
        load: function (asked) {
            asked.locales.forEach(function (locale) { locales[locale.lang] = locale.tree; });
            engine = new CSL.Engine(system, asked.style, asked.lang, asked.force);
        },
        // Null when the style has no bibliography.
        bibliography: function (asked) {
            use(asked.items);
            if (!engine.bibliography.tokens.length) return null;
            return inEach(function (format) {
                var made = engine.makeBibliography();
                if (format === "html") return made[0].bibstart + made[1].join("") + made[0].bibend;
                return made[1].map(trimmed).join(format === "text" ? "\n" : "\n\n");
            });
        },
        citation: function (asked) {
            use(asked.items);
            return inEach(function (format) {
                var cites = JSON.parse(JSON.stringify(asked.cites));
                if (!asked.in_text) return engine.makeCitationCluster(cites);
                var cluster = { citationItems: cites, properties: { mode: "composite", noteIndex: 0 } };
                return engine.previewCitationCluster(cluster, [], [], format);
            });
        },
    };
})();
