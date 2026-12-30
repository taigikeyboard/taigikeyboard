// The composition and the candidate list, drawn at the caret. Nothing here
// reaches the editor until a commit, so its undo stack holds only committed
// words (docs/architecture/web-roadmap.md § Text surface).

/** @typedef {import("../types/shared.d.ts").CaretPoint} CaretPoint */
/** @typedef {import("../types/shared.d.ts").WireCell} WireCell */
/** @typedef {import("../types/shared.d.ts").WireEmit} WireEmit */
/** @typedef {import("../types/shared.d.ts").WireLayout} WireLayout */
/** @typedef {import("../types/shared.d.ts").WireRect} WireRect */
/** @typedef {Extract<WireEmit, { type: "lookupTable" }>} LookupTableEmit */

/**
 * Sets each custom property to its length in pixels.
 * @param {HTMLElement} element
 * @param {Record<string, number>} lengths
 * @returns {void}
 */
function setPixelProperties(element, lengths) {
  for (const [name, length] of Object.entries(lengths)) {
    element.style.setProperty(name, `${length}px`);
  }
}

/**
 * Builds a `<span>` element with the given class name and text content.
 * @param {string} className
 * @param {string} text
 * @returns {HTMLSpanElement}
 */
function span(className, text) {
  const element = document.createElement("span");
  element.className = className;
  element.textContent = text;
  return element;
}

/**
 * One candidate: its key, its script, and the other script when it has one.
 * `isLiteral`: the §34 literal, which takes no key and is centred across its
 * cell (`CandidateItemView.isLiteralCell` on macOS). The Telex guide's rows have
 * no label at all.
 * @param {WireCell} cellData
 * @param {string | undefined} label
 * @param {number} position
 * @param {{ isCurrent: boolean, isLiteral: boolean }} flags
 * @returns {HTMLLIElement}
 */
function drawCell({ text, annotation }, label, position, flags) {
  const { isCurrent, isLiteral } = flags;
  const cell = document.createElement("li");
  cell.dataset.position = String(position);
  cell.setAttribute("aria-current", String(isCurrent));
  cell.toggleAttribute("data-literal", isLiteral);
  cell.append(span("index", label ?? ""), span("text", text));
  if (annotation) {
    cell.append(span("annotation", annotation));
  }
  return cell;
}

/** Between the composition and a list beside it. */
const LIST_GAP = 8;

/**
 * Renders `text` with an inline caret mark at `caret` and zero-character
 * visual syllable gaps at `boundaries` (all Unicode scalar offsets).
 * Placing `.preedit-caret` before `.preedit-gap` at the same index keeps the
 * caret attached to the preceding syllable while keeping `textContent` exact.
 * @param {HTMLElement} container
 * @param {string} text
 * @param {number} caret
 * @param {readonly number[]} [boundaries]
 * @returns {void}
 */
export function renderPreedit(container, text, caret, boundaries = []) {
  const characters = Array.from(text);
  const clampedCaret = Math.max(0, Math.min(caret, characters.length));
  const boundarySet = new Set(
    boundaries.filter((offset) => offset > 0 && offset < characters.length),
  );
  /** @type {Array<string | HTMLSpanElement>} */
  const nodes = [];
  let buffer = "";
  const flush = () => {
    if (buffer.length > 0) {
      nodes.push(buffer);
      buffer = "";
    }
  };
  for (let i = 0; i <= characters.length; i++) {
    if (i === clampedCaret) {
      flush();
      const mark = document.createElement("span");
      mark.className = "preedit-caret";
      mark.textContent = "|";
      nodes.push(mark);
    }
    if (boundarySet.has(i)) {
      flush();
      const gap = document.createElement("span");
      gap.className = "preedit-gap";
      gap.setAttribute("aria-hidden", "true");
      nodes.push(gap);
    }
    if (i < characters.length) {
      buffer += characters[i];
    }
  }
  flush();
  container.replaceChildren(...nodes);
}

export class Panel {
  /** @type {HTMLElement} */
  #root;
  /** @type {HTMLElement} */
  #editor;
  /** @type {HTMLElement} */
  #preedit;
  /** @type {HTMLElement} */
  #list;
  /** @type {HTMLElement} */
  #candidates;
  /** @type {HTMLElement} */
  #arrows;
  /** @type {HTMLButtonElement} */
  #pageUp;
  /** @type {HTMLButtonElement} */
  #pageDown;
  /** @type {HTMLButtonElement} */
  #unfold;
  /** @type {HTMLElement} */
  #ruler;
  /** @type {HTMLElement} */
  #spoken;
  /**
   * The `layout` on screen, `null` for a paged list.
   * @type {WireLayout | null}
   */
  #shownLayout = null;
  /**
   * The cells on screen, to tell a fold from a new list.
   * @type {string | null}
   */
  #shownCells = null;
  /**
   * The mode being left, for the next `place` (`#startUnfold`): the window's
   * size and a copy of the list as drawn.
   * @type {{ width: number, height: number, ghost: HTMLElement } | null}
   */
  #unfoldFrom = null;
  /** @type {Animation[]} */
  #unfolding = [];
  /**
   * The last point `place` was asked for while a mode change played, placed
   * once it ends; `null` when none waits.
   * @type {CaretPoint | null}
   */
  #placeAfterUnfold = null;
  /**
   * That copy while the change plays: the drawings the new mode does not have.
   * @type {HTMLElement | null}
   */
  #ghost = null;

  /**
   * `onPick(position)`: a click on a cell, `data-position` as drawn.
   * `onTurnPage(isForward)`: a click on a page arrow.
   * `onScrolled(offset)`: the wheel moved the unfolded grid.
   * `ruler`: outside `root`, which `hidden` would stop laying out.
   * `spoken`: a live region outside `root`, which `hidden` would silence.
   * @param {HTMLElement} root
   * @param {HTMLElement} ruler
   * @param {HTMLElement} spoken
   * @param {(position: number) => void} onPick
   * @param {(isForward: boolean) => void} onTurnPage
   * @param {(offset: number) => void} onScrolled
   */
  constructor(root, ruler, spoken, onPick, onTurnPage, onScrolled) {
    this.#root = root;
    this.#ruler = ruler;
    this.#spoken = spoken;
    this.#editor = /** @type {HTMLElement} */ (root.parentElement);
    this.#preedit = /** @type {HTMLElement} */ (
      this.#editor.querySelector("#preedit")
    );
    this.#list = /** @type {HTMLElement} */ (root.querySelector("#list"));
    this.#candidates = /** @type {HTMLElement} */ (
      root.querySelector("#candidates")
    );
    this.#arrows = /** @type {HTMLElement} */ (
      root.querySelector("#page-arrows")
    );
    this.#pageUp = /** @type {HTMLButtonElement} */ (
      root.querySelector("#page-up")
    );
    this.#pageDown = /** @type {HTMLButtonElement} */ (
      root.querySelector("#page-down")
    );
    this.#unfold = /** @type {HTMLButtonElement} */ (
      root.querySelector("#unfold")
    );
    this.#pageUp.addEventListener("click", () => onTurnPage(false));
    this.#pageDown.addEventListener("click", () => onTurnPage(true));
    // A collapsed list's page down is its unfolding (`navigate_collapsed`).
    this.#unfold.addEventListener("click", () => onTurnPage(true));
    this.#candidates.addEventListener("scroll", () => {
      onScrolled(this.#candidates.scrollTop);
    });
    // Focus stays in the editor, which a commit needs.
    for (const part of [root, this.#preedit]) {
      part.addEventListener("mousedown", (event) => event.preventDefault());
    }
    this.#candidates.addEventListener("click", (event) => {
      const cell =
        event.target instanceof Element ? event.target.closest("li") : null;
      if (cell) {
        onPick(Number(cell.dataset.position));
      }
    });
  }

  /** @returns {boolean} */
  get isShown() {
    return !this.#root.hidden || this.#preedit.hasChildNodes();
  }

  /**
   * Reports whether `node` lies inside the candidate panel or preedit overlay.
   * @param {Node | null} node
   * @returns {boolean}
   */
  contains(node) {
    return this.#root.contains(node) || this.#preedit.contains(node);
  }

  /**
   * `caret` and `boundaries` count Unicode scalars.
   * @param {string} text
   * @param {number} caret
   * @param {readonly number[]} [boundaries]
   * @returns {void}
   */
  showPreedit(text, caret, boundaries = []) {
    renderPreedit(this.#preedit, text, caret, boundaries);
  }

  /** @returns {void} */
  clearPreedit() {
    this.#preedit.replaceChildren();
  }

  /**
   * `[maximumWindowWidth, ...widths]` of `[text, fontSize]` runs, as drawn: the
   * DOM rather than a canvas, whose widths fall short in WebKit under the
   * default font (web-guidelines.md). One write and one read.
   * @param {string} runsJson
   * @returns {Float32Array}
   */
  measure(runsJson) {
    const runs = /** @type {Array<[string, number]>} */ (JSON.parse(runsJson));
    const spans = runs.map(([text, fontSize]) => {
      const run = span("", text);
      run.style.fontSize = `${fontSize}px`;
      return run;
    });
    const windowWidth = this.#ruler.parentElement?.clientWidth ?? 0;
    this.#ruler.replaceChildren(...spans);
    const widths = spans.map((run) => run.getBoundingClientRect().width);
    this.#ruler.replaceChildren();
    return Float32Array.of(windowWidth, ...widths);
  }

  /**
   * Renders a `lookupTable` emit in either expandable layout or paged mode.
   * @param {LookupTableEmit} table
   * @returns {void}
   */
  showTable(table) {
    this.#endUnfold();
    setPixelProperties(this.#root, table.lengths);
    if (table.layout) {
      this.#showLaidOut(table, table.layout);
    } else {
      this.#showPage(table);
    }
    this.#syncVisibility();
  }

  /**
   * A list `ExpandableListModel` holds: a packed row or a column, or the grid.
   * @param {LookupTableEmit} table
   * @param {WireLayout} layout
   * @returns {void}
   */
  #showLaidOut({ cells, labels, cursor }, layout) {
    const list = this.#candidates;
    const { collapsed, rows, isColumn, isExpanded } = layout;
    // A new list arrives collapsed too; only the same cells fold.
    const cellsJson = JSON.stringify(cells);
    this.#unfoldFrom =
      layout.transition &&
      this.#shownLayout &&
      this.#shownLayout.isExpanded !== isExpanded &&
      this.#shownCells === cellsJson
        ? this.#snapshot()
        : null;
    this.#shownLayout = layout;
    this.#shownCells = cellsJson;
    const labelOf = new Map(
      layout.keyed.map((index, at) => [index, labels[at]]),
    );
    /**
     * @param {number} index
     * @returns {HTMLLIElement}
     */
    const draw = (index) =>
      drawCell(cells[index], labelOf.get(index), index, {
        isCurrent: index === cursor,
        isLiteral: layout.leadCellIsUnkeyed && index === 0,
      });
    const drawn = isExpanded
      ? rows.flatMap((row, at) =>
          row.map(({ index, start, span: columns }) => {
            const cell = draw(index);
            cell.style.gridRow = `${at + 1}`;
            cell.style.gridColumn = `${start + 1} / span ${columns}`;
            return cell;
          }),
        )
      : collapsed.map(({ index, width }) => {
          const cell = draw(index);
          if (!isColumn) {
            // The model's width exactly: it rounds each measured text up, and
            // CSS draws the text at its own fraction.
            cell.style.width = `${width}px`;
          }
          return cell;
        });
    const isRow = !isColumn && !isExpanded;
    this.#setShape({
      row: isRow,
      grid: isExpanded,
      vertical: isColumn && !isExpanded,
      inline: isColumn,
    });
    // A row that runs past one page keeps the model's width, so the window
    // does not change width with each list's first page (macOS PR #894).
    this.#keepWidth(isRow ? layout.collapsedWidth : 0, collapsed.length);
    const lengths = {
      "--candidate-item": layout.itemHeight,
      // A column keeps its height as it unfolds, so its rows are the model's.
      "--candidate-row": layout.itemHeight,
      "--candidate-column": layout.columnWidth,
      "--candidate-window": layout.windowHeight,
      "--candidate-grid": layout.gridHeight,
      "--candidate-peek": layout.peek,
      "--candidate-band-x": layout.keyedBand?.x ?? 0,
      "--candidate-band-y": layout.keyedBand?.y ?? 0,
      "--candidate-band-width": layout.keyedBand?.width ?? 0,
      "--candidate-band-height": layout.keyedBand?.height ?? 0,
      "--candidate-primary": layout.primaryColumn ?? 0,
    };
    setPixelProperties(list, lengths);
    // A count, not a length: the `px` loop above would break `repeat()`.
    list.style.setProperty("--candidate-columns", `${layout.columns}`);
    list.replaceChildren(...drawn);
    if (isExpanded) {
      list.scrollTop = layout.scrollY;
    }
    this.#speak(labelOf.get(cursor), cells[cursor]);
    // An unfolded column that pages keeps its chevron column on every page.
    this.#arrows.hidden = isExpanded ? !layout.isPaged : !layout.hasOverflow;
    this.#pageUp.hidden = true;
    this.#pageDown.hidden = true;
    this.#unfold.hidden = isExpanded && !layout.hasNextPage;
    this.#unfold.toggleAttribute("data-column", isColumn);
  }

  /**
   * The reply carries the whole list; the page in view is the cursor's, as
   * the session pages it (`page`): a horizontal row breaks where its measured
   * cells fill the width. A table with no `page` pages every `pageSize`.
   * @param {LookupTableEmit} table
   * @returns {void}
   */
  #showPage({
    cells,
    labels,
    cursor,
    cursorVisible,
    pageSize,
    vertical,
    page,
  }) {
    this.#forgetLayout();
    this.#setShape({ vertical, inline: vertical });
    this.#candidates.style.removeProperty("--candidate-row");
    const start = page?.start ?? Math.floor(cursor / pageSize) * pageSize;
    const end = page?.end ?? Math.min(start + pageSize, cells.length);
    const shown = cells.slice(start, end);
    // A list that runs past one page keeps one width from page to page and
    // list to list, so the window's right edge does not wander.
    this.#keepWidth(vertical ? 0 : (page?.minWidth ?? 0), shown.length);
    this.#candidates.replaceChildren(
      ...shown.map((cell, position) =>
        drawCell(cell, labels[position], position, {
          isCurrent: cursorVisible && start + position === cursor,
          isLiteral: page
            ? page.leadCellIsUnkeyed && start + position === 0
            : labels[position] === "",
        }),
      ),
    );
    const position = cursorVisible ? cursor - start : 0;
    this.#speak(labels[position], shown[position]);
    // A column has no arrows on macOS either: it shows a scroller there.
    this.#arrows.hidden = vertical || (start === 0 && end >= cells.length);
    this.#pageUp.disabled = start === 0;
    this.#pageDown.disabled = end >= cells.length;
    this.#pageUp.hidden = false;
    this.#pageDown.hidden = false;
    this.#unfold.hidden = true;
  }

  /**
   * `inline`: a cell holds its scripts side by side.
   * @param {{ row?: boolean, grid?: boolean, vertical?: boolean, inline?: boolean }} shape
   * @returns {void}
   */
  #setShape({ row, grid, vertical, inline }) {
    const list = this.#candidates;
    list.toggleAttribute("data-row", Boolean(row));
    list.toggleAttribute("data-grid", Boolean(grid));
    list.toggleAttribute("data-vertical", Boolean(vertical));
    list.toggleAttribute("data-inline", Boolean(inline));
  }

  /**
   * A row's width, 0 for its cells' own. The session packs a row of several
   * cells to at most `width` from text widths it rounds up, and CSS draws
   * each text at its own fraction: the row is held at `width`, and a cell
   * that would push past it gives way (`min-width: 0` in `style.css`). One
   * cell may be wider: a word longer than the budget gets a page of its own
   * at its own width.
   * @param {number} width
   * @param {number} cellCount
   * @returns {void}
   */
  #keepWidth(width, cellCount = 0) {
    const style = this.#candidates.style;
    if (width > 0) {
      style.minWidth = `${width}px`;
    } else {
      style.removeProperty("min-width");
    }
    if (width > 0 && cellCount > 1) {
      style.maxWidth = `${width}px`;
    } else {
      style.removeProperty("max-width");
    }
  }

  /** @returns {void} */
  #forgetLayout() {
    this.#shownLayout = null;
    this.#shownCells = null;
    this.#unfoldFrom = null;
  }

  /**
   * Focus stays in the editor, so a screen reader hears the list only here:
   * the one cell Enter would take, not the page on every key.
   * @param {string | undefined} label
   * @param {WireCell | undefined} cell
   * @returns {void}
   */
  #speak(label, cell) {
    this.#spoken.textContent = [label, cell?.text, cell?.annotation]
      .filter(Boolean)
      .join(" ");
  }

  /**
   * The window's size and a still copy of the list where it is drawn, ids
   * dropped, taken before the new mode replaces it. Classes, not ids, style
   * the list, so the copy draws as the original did.
   * @returns {{ width: number, height: number, ghost: HTMLElement }}
   */
  #snapshot() {
    const window = this.#root.getBoundingClientRect();
    const list = this.#list.getBoundingClientRect();
    const ghost = /** @type {HTMLElement} */ (this.#list.cloneNode(true));
    for (const element of [ghost, ...ghost.querySelectorAll("[id]")]) {
      element.removeAttribute("id");
    }
    ghost.setAttribute("aria-hidden", "true");
    ghost.dataset.ghost = "";
    Object.assign(ghost.style, {
      position: "absolute",
      left: `${list.left - window.left}px`,
      top: `${list.top - window.top}px`,
      width: `${list.width}px`,
      height: `${list.height}px`,
      pointerEvents: "none",
      // Under the list, over the window's glass: the band it carries lies
      // under the cells, as the keyed band always does.
      zIndex: "-1",
    });
    return { width: window.width, height: window.height, ghost };
  }

  /**
   * Plays the model's `ModeTransition` as macOS does: the window eases to
   * its new size while every drawing moves and fades from its old frame to
   * its new one — the new mode's cells on the list, the old mode's on the
   * still copy laid over it — the chevron with them, and the keyed band
   * fading in on the grid or out with it. Tracks carry frames; only their
   * differences are used, so every drawing moves relative to where the
   * page drew it. After `place`: an animation changes what `offsetHeight`
   * reads, so a `place` while it plays waits for its end.
   * @returns {void}
   */
  #startUnfold() {
    const from = this.#unfoldFrom;
    this.#unfoldFrom = null;
    const transition = this.#shownLayout?.transition;
    if (
      !from ||
      !this.#shownLayout ||
      !transition ||
      matchMedia("(prefers-reduced-motion: reduce)").matches
    ) {
      return;
    }
    const timing = {
      duration: this.#shownLayout.animationMilliseconds,
      easing: "ease-in-out",
    };
    const to = this.#root.getBoundingClientRect();
    // The list holds its final size while the window eases around it, as
    // the Mac's cells lie still under the moving frame: every track's
    // difference is then measured from where the cell will stay.
    const list = this.#list.getBoundingClientRect();
    Object.assign(this.#list.style, {
      width: `${list.width}px`,
      height: `${list.height}px`,
    });
    const { ghost } = from;
    this.#root.append(ghost);
    this.#ghost = ghost;
    const window = this.#root.animate(
      {
        width: [`${from.width}px`, `${to.width}px`],
        height: [`${from.height}px`, `${to.height}px`],
      },
      timing,
    );
    window.onfinish = () => {
      if (this.#unfolding[0] === window) {
        const point = this.#placeAfterUnfold;
        this.#endUnfold();
        if (point) {
          this.place(point);
        }
      }
    };
    this.#unfolding = [window];
    /**
     * @param {Element} element
     * @param {PropertyIndexedKeyframes} keyframes
     * @param {string} [pseudoElement]
     */
    const play = (element, keyframes, pseudoElement) => {
      this.#unfolding.push(
        element.animate(keyframes, { ...timing, pseudoElement }),
      );
    };
    /**
     * @param {WireRect} a
     * @param {WireRect} b
     * @returns {string}
     */
    const offset = (a, b) => `${a.x - b.x}px ${a.y - b.y}px`;
    const still = "0px 0px";
    /**
     * @param {Element} container
     * @returns {Map<string | undefined, HTMLElement>}
     */
    const byPosition = (container) =>
      new Map(
        Array.from(container.children, (child) => {
          const cell = /** @type {HTMLElement} */ (child);
          return [cell.dataset.position, cell];
        }),
      );
    const ghostList = /** @type {HTMLElement} */ (
      ghost.querySelector(".candidates")
    );
    const drawn = byPosition(this.#candidates);
    const left = byPosition(ghostList);
    const incoming = transition.isExpanding ? "expanded" : "collapsed";
    // A new-mode drawing eases into where the page drew it; an old-mode one,
    // on the copy, eases out of it. Widths are read before anything moves.
    const moves = transition.cells.flatMap((track) => {
      const isIncoming = track.layer === incoming || track.layer === "shared";
      const cell = (isIncoming ? drawn : left).get(String(track.index));
      return cell
        ? [
            {
              cell,
              isIncoming,
              track,
              width: cell.getBoundingClientRect().width,
            },
          ]
        : [];
    });
    const moved = new Set();
    for (const { cell, isIncoming, track, width } of moves) {
      const { from: start, to: end } = track;
      /** @type {PropertyIndexedKeyframes} */
      const keyframes = {
        translate: isIncoming
          ? [offset(start, end), still]
          : [still, offset(end, start)],
        opacity: [track.fromAlpha, track.toAlpha],
      };
      // A cell that changes width eases it too, by the model's difference
      // from the width the page drew — a collapsed column's cells are
      // narrower than the model's frame.
      const grow = end.width - start.width;
      if (grow !== 0) {
        keyframes.width = isIncoming
          ? [`${width - grow}px`, `${width}px`]
          : [`${width}px`, `${width + grow}px`];
      }
      if (!isIncoming) {
        moved.add(cell);
      }
      play(cell, keyframes);
    }
    // The copy keeps only the drawings the new mode has no twin for.
    for (const cell of left.values()) {
      if (!moved.has(cell)) {
        cell.style.visibility = "hidden";
      }
    }
    const { chevron } = transition;
    const chevronOpacity = [chevron.fromAlpha, chevron.toAlpha];
    const ghostArrows = /** @type {HTMLElement} */ (
      ghost.querySelector(".page-arrows")
    );
    if (this.#arrows.hidden) {
      play(ghostArrows, {
        translate: [still, offset(chevron.to, chevron.from)],
        opacity: chevronOpacity,
      });
    } else {
      ghostArrows.hidden = true;
      play(this.#arrows, {
        translate: [offset(chevron.from, chevron.to), still],
        opacity: chevronOpacity,
      });
    }
    play(
      transition.isExpanding ? this.#candidates : ghostList,
      { opacity: transition.isExpanding ? [0, 1] : [1, 0] },
      "::before",
    );
  }

  /**
   * Stops a mode change mid-way or once played: every drawing back to where
   * the page put it, the copy gone. A `place` left waiting is dropped: the
   * callers that stop a change mid-way (`showTable`, `hideTable`) are
   * followed by their own `place`, or leave the panel hidden.
   * @returns {void}
   */
  #endUnfold() {
    for (const animation of this.#unfolding) {
      animation.cancel();
    }
    this.#unfolding = [];
    this.#placeAfterUnfold = null;
    this.#ghost?.remove();
    this.#ghost = null;
    this.#list.style.removeProperty("width");
    this.#list.style.removeProperty("height");
  }

  /** @returns {void} */
  hideTable() {
    this.#endUnfold();
    this.#forgetLayout();
    this.#setShape({});
    this.#keepWidth(0);
    this.#candidates.replaceChildren();
    this.#arrows.hidden = true;
    this.#spoken.textContent = "";
    this.#syncVisibility();
  }

  /** @returns {void} */
  clear() {
    this.clearPreedit();
    this.hideTable();
  }

  /**
   * The composition on the caret's own line, over the text there, and the list
   * under that line, or above it, or beside it where neither has the room: it
   * never covers the composition, Copy or Clear. A caret scrolled out of view
   * leaves both at the editor's edge; a caret in the title, above the editor,
   * brings them up to `minTop`. While a fold or unfold plays, the
   * window's size is the animation's, so the last point asked for waits for
   * its end (`#startUnfold`).
   * @param {CaretPoint} point
   * @returns {void}
   */
  place(point) {
    if (this.#unfolding.length > 0) {
      this.#placeAfterUnfold = point;
      return;
    }
    const { left, top, lineHeight, minTop = 0 } = point;
    const editor = this.#editor;
    const preedit = this.#preedit;
    const lineTop = Math.max(minTop, Math.min(top, editor.clientHeight));
    const start = Math.max(
      0,
      Math.min(left, editor.clientWidth - preedit.offsetWidth),
    );
    preedit.style.left = `${start}px`;
    const height = preedit.offsetHeight || lineHeight;
    const line = Math.max(
      minTop,
      Math.min(lineTop, editor.clientHeight - height),
    );
    preedit.style.top = `${line}px`;

    const room = Math.min(
      editor.clientHeight,
      window.innerHeight - editor.getBoundingClientRect().top,
    );
    this.#fitList(room);
    const root = this.#root;
    const below = line + height;
    const above = line - root.offsetHeight;
    const roomRight = editor.clientWidth - root.offsetWidth;
    let listLeft = Math.max(0, Math.min(start, roomRight));
    let listTop = below;
    if (below + root.offsetHeight > room) {
      listTop = above;
      if (above < 0) {
        const after = start + preedit.offsetWidth + LIST_GAP;
        const before = start - root.offsetWidth - LIST_GAP;
        if (after <= roomRight || before >= 0) {
          listLeft = after <= roomRight ? after : before;
          listTop = Math.max(0, Math.min(line, room - root.offsetHeight));
        } else {
          // No side holds the whole list: the taller side takes it, and the
          // list scrolls in what that side has.
          const roomBelow = room - below;
          this.#fitList(Math.max(roomBelow, line));
          listTop = roomBelow >= line ? below : line - root.offsetHeight;
        }
      }
    }
    root.style.left = `${listLeft}px`;
    root.style.top = `${listTop}px`;
    this.#startUnfold();
  }

  /**
   * The model's five rows and a half, or a column, can pass a short editor or
   * the room beside the composition: the list takes what there is and
   * scrolls. A row is one line, and never has to.
   * @param {number} room
   * @returns {void}
   */
  #fitList(room) {
    const list = this.#candidates;
    list.style.removeProperty("max-height");
    if (!list.matches("[data-grid], [data-vertical]")) {
      return;
    }
    const excess = this.#root.offsetHeight - room;
    if (excess > 0) {
      list.style.maxHeight = `${list.offsetHeight - excess}px`;
      // The list's own scroll only: `scrollIntoView` also scrolls the page,
      // which a panel still at the last key's place would send down.
      const cell = list.querySelector('[aria-current="true"]');
      if (cell) {
        const cellBox = cell.getBoundingClientRect();
        const listTop = list.getBoundingClientRect().top;
        const above = cellBox.top - listTop;
        const below = cellBox.bottom - listTop - list.clientHeight;
        if (above < 0) {
          list.scrollTop += above;
        } else if (below > 0) {
          list.scrollTop += below;
        }
      }
    }
  }

  /** @returns {void} */
  #syncVisibility() {
    this.#root.hidden = !this.#candidates.hasChildNodes();
  }
}
