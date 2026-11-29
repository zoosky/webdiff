// Feature f468: keep the current page in view in the section navigation.
//
// The Open and Done lists of a large section (600 features, 500 bugs)
// scroll inside their panel. When the panel opens, or when the reader
// switches to the tab that holds the current page, this script scrolls
// that list so the current page sits in the middle. The tabs themselves
// need no script; see partials/section-nav.html.jinja.
(function () {
    "use strict";

    function centerCurrent(details) {
        var current = details.querySelector('.docs-nav-list [aria-current="page"]');
        if (!current) return;
        var list = current.closest(".docs-nav-list");
        // A list in the hidden tab has no height; it centers when shown.
        if (!list || !list.clientHeight) return;
        list.scrollTop = current.offsetTop - list.clientHeight / 2 + current.offsetHeight / 2;
    }

    Array.prototype.forEach.call(
        document.querySelectorAll("details.docs-nav-details"),
        function (details) {
            if (details.open) centerCurrent(details);
            details.addEventListener("toggle", function () {
                if (details.open) centerCurrent(details);
            });
            details.addEventListener("change", function (event) {
                if (event.target.classList.contains("docs-nav-tab-input")) {
                    centerCurrent(details);
                }
            });
        }
    );
})();
