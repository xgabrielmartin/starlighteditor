;;; starlight-backdrop.el --- The Starlight background around your text  -*- lexical-binding: t; -*-

;; Copyright (c) 2026 Helsing. MIT license (see ../LICENSE).

;;; Commentary:

;; WHAT THIS NEEDS TO WORK IN EMACS
;;
;; * Emacs 27.1 or newer. Tested on Emacs 31.1, in the terminal
;;   (emacs -nw) and in the Emacs app.
;; * starlight-core.el, from the same folder, and the sky photos in
;;   ../shared/skies (starlight1.bin .. starlight7.bin). If you copy the
;;   files somewhere else, set `starlight-backdrop-sky-directory'.
;;   Nothing to compile and nothing to install from ELPA.
;; * Colours: the GUI always has 24-bit colour. In a terminal Emacs needs
;;   to know the terminal has it too: run it with COLORTERM=truecolor
;;   (most modern terminals set that already), or the nebula is squeezed
;;   into 256 colours and looks banded.
;; * A font with the star glyphs: Braille dots (U+2801..U+2880), the
;;   bullets . · ∙ •, and ✧ ☆ ✦ ★ ✴. Most monospaced fonts have the
;;   bullets; Emacs falls back to another font for the rest, which is fine
;;   in a terminal and in the GUI. A monospaced font, as for any
;;   terminal-style editing.
;;
;; HOW TO TURN IT ON
;;
;;   (add-to-list 'load-path "/path/to/starlighteditor/ports/elisp")
;;   (require 'starlight-backdrop)
;;   (starlight-backdrop-mode 1)          ; M-x starlight-backdrop-mode toggles it
;;
;; Settings (M-x customize-group RET starlight-backdrop):
;;
;;   (setq starlight-backdrop-sky 2)          ; Starlight 1..7
;;   (setq starlight-backdrop-intensity 10)   ; 1..10: how strong the nebula is
;;   (setq starlight-backdrop-speed 3)        ; 1..10: twinkle and meteor speed
;;
;; The settings take effect on the next frame.
;;
;; THEMES AND "SEE-THROUGH"
;;
;; With a theme that sets a background (any dark theme, or the GUI), the
;; nebula is blended over that background. In a terminal with no theme
;; background (Emacs -nw with the terminal's own colours), only the stars
;; are drawn, over the terminal's background: the same as the editors'
;; "transparent" setting.
;;
;; HOW IT DRAWS
;;
;; Emacs has no layer behind its text, so the sky is drawn *around* the
;; text, which is what the line rule asks for anyway. On every frame (24 a
;; second) the selected window gets overlays:
;;
;; * the blank part at the start of a line is shown as sky (a `display'
;;   string of the same width), up to 3 columns before the first character;
;; * after the last character: 3 plain columns, then sky to the window
;;   edge (an `after-string');
;; * blank lines are all sky, and the rows past the end of the buffer are
;;   filled too (an `after-string' at the end of the buffer).
;;
;; The overlays belong to the selected window only (the `window' overlay
;; property), so other windows on the same buffer stay plain. Nothing in
;; the buffer changes: no text, no undo, no modified flag.
;;
;; KNOWN LIMITS
;;
;; * The selected window only.
;; * A line wider than the window, when wrapped, gets sky only at its
;;   start; with `truncate-lines' it gets none after the text.
;; * Trailing spaces and tabs are shown as sky, as the line rule says, so
;;   they are not visible as blanks while the mode is on.
;; * Variable-pitch fonts and text scaling (C-x C-+) break the columns.
;; * In the GUI, glyphs from a fallback font that is not exactly one column
;;   wide are padded (or swapped for a stand-in) so the sky does not wobble;
;;   this needs Emacs 29.1 or newer (`string-pixel-width').
;; * Byte-compile this file and the core: from source they run several
;;   times slower.
;; * Resizing the window rebuilds the star field: about 25-50 ms for a
;;   120 x 45 window, byte-compiled.
;; * Each frame rebuilds a few overlays per visible line; see the README
;;   for what that costs.

;;; Code:

(require 'cl-lib)
(require 'starlight-core)

(defgroup starlight-backdrop nil
  "The Starlight background around the text."
  :group 'faces)

(defconst starlight-backdrop--here
  (file-name-directory (or load-file-name buffer-file-name default-directory)))

(defcustom starlight-backdrop-sky-directory
  (expand-file-name "../shared/skies" starlight-backdrop--here)
  "Folder holding starlight1.bin .. starlight7.bin."
  :type 'directory)

(defcustom starlight-backdrop-sky 2
  "Which Starlight, 1..7. 1 has a bright core, 3 is stars on black,
6 has green stars only."
  :type 'integer)

(defcustom starlight-backdrop-intensity 10
  "How strong the nebula is, 1..10."
  :type 'integer)

(defcustom starlight-backdrop-speed 3
  "How fast the stars twinkle and the meteors fly, 1..10."
  :type 'integer)

(defcustom starlight-backdrop-merge 6
  "Neighbouring cells whose colours differ by at most this much (0..255,
in each channel) share one colour. 0 draws every cell exactly as the
spec says; 6 looks the same and roughly halves the time Emacs spends
redrawing, because the smooth nebula otherwise needs a face per cell."
  :type 'integer)

(defcustom starlight-backdrop-fps 24
  "Frames a second."
  :type 'integer)

(defvar starlight-backdrop--sky nil "The sky (from `starlight-core-new').")
(defvar starlight-backdrop--sky-n nil "The sky number `starlight-backdrop--sky' was made for.")
(defvar starlight-backdrop--frame nil "The last painted frame.")
(defvar starlight-backdrop--timer nil)
(defvar starlight-backdrop--last nil "Time of the last frame, from `float-time'.")
(defvar starlight-backdrop--overlays nil "Overlays drawn by the last frame.")
(defvar starlight-backdrop--faces (make-hash-table :test 'eql)
  "Face plist for each (fg . bg) colour pair, keyed by fg * 2^25 + bg.")

(defun starlight-backdrop--base ()
  "The theme background as #xRRGGBB, or nil when there is none."
  (let ((bg (face-background 'default nil t)))
    (unless (or (null bg) (member bg '("unspecified-bg" "unspecified")))
      (let ((rgb (color-values bg)))
        (when rgb
          (+ (* (ash (nth 0 rgb) -8) 65536) (* (ash (nth 1 rgb) -8) 256) (ash (nth 2 rgb) -8)))))))

(defun starlight-backdrop--face (fg bg)
  "A face plist for FG on BG (#xRRGGBB); BG nil keeps the terminal's own."
  (let ((key (+ (* fg 33554432) (or bg 16777216))))
    (or (gethash key starlight-backdrop--faces)
        (puthash key (if bg
                         (list :foreground (format "#%06x" fg) :background (format "#%06x" bg))
                       (list :foreground (format "#%06x" fg)))
                 starlight-backdrop--faces))))

(defsubst starlight-backdrop--near (a b tol)
  "Non-nil when #xRRGGBB colours A and B differ by at most TOL in each channel."
  (or (= a b)
      (and (> tol 0)
           (<= (abs (- (ash a -16) (ash b -16))) tol)
           (<= (abs (- (logand (ash a -8) 255) (logand (ash b -8) 255))) tol)
           (<= (abs (- (logand a 255) (logand b 255))) tol))))

(defvar starlight-backdrop--fix nil
  "In the GUI: hash table, glyph -> (STAND-IN . PAD) for glyphs the font
does not draw exactly one column wide; nil when all fit (or in a terminal).")
(defvar starlight-backdrop--row-height nil
  "In the GUI: the pixel height of a row holding the tallest glyph, when a
fallback font makes it taller than plain text; nil otherwise. Every row
gets at least this height, so rows do not grow and shrink as glyphs come
and go (on Linux a fallback font for some star glyphs can be taller).")
(defvar starlight-backdrop--fix-font nil "The font `starlight-backdrop--fix' was made for.")

(defconst starlight-backdrop--stand-ins
  '((#x2801 . (#x02D9 ?')) (#x2808 . (#x02D9 ?')) (#x2802 . (#xB7)) (#x2810 . (#xB7))
    (#x2804 . (#xB7)) (#x2820 . (#xB7)) (#x2840 . (?.)) (#x2880 . (?.))
    (#x2727 . (?+)) (#x2606 . (?*)) (#x2726 . (?+)) (#x2605 . (?*)) (#x2734 . (?*))
    (#x2022 . (#xB7)) (#x2219 . (#xB7)))
  "Stand-ins to try, in order, for a glyph wider than one column.")

(defun starlight-backdrop--check-glyphs (win)
  "In the GUI, measure every glyph once per font.
Emacs takes a character the default font lacks from another font, at that
font's own width: with Menlo on macOS some star glyphs are a pixel narrower
than a column and some symbols a pixel wider. Left alone, a row's
cells would drift sideways as its glyphs change, so the background would
wobble (or wrap). A narrow glyph gets a thin pad after it; a wide one is
swapped for a stand-in that fits."
  (let ((frame (window-frame win)))
    (if (not (and (display-graphic-p frame) (fboundp 'string-pixel-width)))
        (setq starlight-backdrop--fix nil starlight-backdrop--fix-font nil starlight-backdrop--row-height nil)
      (let ((font (face-font 'default frame)))
        (unless (equal font starlight-backdrop--fix-font)
          (setq starlight-backdrop--fix-font font
                starlight-backdrop--fix (make-hash-table :test 'eql))
          (with-selected-frame frame
            (let ((cw (frame-char-width frame)))
              (dolist (c starlight-core-glyphs)
                (let ((w (string-pixel-width (string c))) (use c))
                  (when (> w cw)
                    (setq use (or (cl-find-if (lambda (r) (<= (string-pixel-width (string r)) cw))
                                              (alist-get c starlight-backdrop--stand-ins))
                                  ?.)
                          w (string-pixel-width (string use))))
                  (unless (and (eq use c) (= w cw))
                    (puthash c (cons use (- cw w)) starlight-backdrop--fix))))
              (when (= (hash-table-count starlight-backdrop--fix) 0)
                (setq starlight-backdrop--fix nil))
              (setq starlight-backdrop--row-height
                    (when (fboundp 'buffer-text-pixel-size)
                      (let ((plain (with-temp-buffer
                                     (insert "x")
                                     (cdr (buffer-text-pixel-size nil win))))
                            (tall (with-temp-buffer
                                    (dolist (c starlight-core-glyphs)
                                      (let ((f (and starlight-backdrop--fix (gethash c starlight-backdrop--fix))))
                                        (insert (if f (car f) c))))
                                    (cdr (buffer-text-pixel-size nil win)))))
                        (and (> tall plain) tall)))))))))))

(defun starlight-backdrop--fit (s inline)
  "S with every glyph made exactly one column wide.
See `starlight-backdrop--check-glyphs'.
Returns (STRING . PAD). With INLINE, each narrow glyph is followed by a
thin space and PAD is 0 (for an `after-string'). Without it the pads are
added up in PAD for the caller to put after the string: a `display' string
cannot hold `display' properties of its own."
  (if (null starlight-backdrop--fix)
      (cons s 0)
    (let ((parts '()) (pad 0) (n (length s)) (start 0) (i 0))
      (while (< i n)
        (let ((fix (gethash (aref s i) starlight-backdrop--fix)))
          (when fix
            ;; A new string, not `aset': a stand-in may take more bytes.
            (let ((ch (if (eq (car fix) (aref s i))
                          (substring s i (1+ i))
                        (apply #'propertize (string (car fix)) (text-properties-at i s)))))
              (push (substring s start i) parts)
              (push ch parts)
              (setq start (1+ i))
              (when (> (cdr fix) 0)
                (if inline
                    (push (apply #'propertize " " 'display (list 'space :width (list (cdr fix)))
                                 (text-properties-at i s))
                          parts)
                  (setq pad (+ pad (cdr fix))))))))
        (setq i (1+ i)))
      (push (substring s start) parts)
      (cons (apply #'concat (nreverse parts)) pad))))

(defun starlight-backdrop--row (y from to see-through)
  "Sky for columns [FROM, TO) of row Y of the frame, as a propertized string."
  (let* ((cols (starlight-core-cols starlight-backdrop--sky))
         (rows (starlight-core-rows starlight-backdrop--sky))
         (from (max from 0)) (to (min to cols)))
    (if (or (>= y rows) (>= from to))
        (make-string (max 0 (- to from)) ?\s)
      (let* ((ch (nth 0 starlight-backdrop--frame)) (fg (nth 1 starlight-backdrop--frame))
             (bg (nth 2 starlight-backdrop--frame))
             (base (* y cols))
             (s (concat (cl-subseq ch (+ base from) (+ base to))))
             (tol starlight-backdrop-merge)
             (run 0))
        ;; One face per run of cells with the same colours. A blank cell
        ;; has no visible foreground, so it joins whatever run it is in:
        ;; fewer runs means far less drawing, above all in the Emacs app.
        (while (< run (- to from))
          (let* ((i (+ base from run))
                 (blank (= (aref ch i) 32))
                 (f (aref fg i)) (b (aref bg i))
                 (end (1+ run)))
            (while (and (< end (- to from))
                        (let ((j (+ base from end)))
                          (and (starlight-backdrop--near (aref bg j) b tol)
                               (cond ((= (aref ch j) 32))
                                     (blank (setq blank nil f (aref fg j)))
                                     (t (starlight-backdrop--near (aref fg j) f tol))))))
              (setq end (1+ end)))
            (put-text-property run end 'face (starlight-backdrop--face f (unless see-through b)) s)
            (setq run end)))
        s))))

(defvar starlight-backdrop--spare nil "Overlays of the last frame not reused yet.")

(defun starlight-backdrop--overlay (win beg end display after &optional height)
  "An overlay from BEG to END in WIN: DISPLAY, AFTER, HEIGHT.
DISPLAY is shown in place of the text and AFTER after it (either may be
nil); HEIGHT is its `line-height'. Overlays of the last frame are
reused, and one that would not change is not touched at all, so Emacs
can keep its screen line as it is."
  (let ((o (pop starlight-backdrop--spare)))
    (cond
     ((and o (eq (overlay-buffer o) (current-buffer))
           (= (overlay-start o) beg) (= (overlay-end o) end)
           (eq (overlay-get o 'window) win)
           (equal-including-properties (overlay-get o 'display) display)
           (equal-including-properties (overlay-get o 'after-string) after)
           (eql (overlay-get o 'line-height) height)))
     (t
      (if o
          (move-overlay o beg end (current-buffer))
        (setq o (make-overlay beg end nil t nil))
        (overlay-put o 'starlight-backdrop t))
      (overlay-put o 'window win)
      (overlay-put o 'display display)
      (overlay-put o 'after-string after)
      (overlay-put o 'line-height height)))
    (push o starlight-backdrop--overlays)
    o))

(defun starlight-backdrop--clear ()
  "Delete every overlay of the last frame."
  (mapc #'delete-overlay starlight-backdrop--overlays)
  (mapc #'delete-overlay starlight-backdrop--spare)
  (setq starlight-backdrop--overlays nil starlight-backdrop--spare nil))

(defun starlight-backdrop--cover (win beg end col from y see-through)
  "Show the blanks BEG..END of WIN, which start at column COL, as sky up to
column FROM and as plain blanks after it (the margin before the text).
One overlay per character: Emacs moves point out of a `display' string
that spans several characters, which would make the cursor jump over the
indentation, but it never needs to for a single character."
  (let ((p beg))
    (while (< p end)
      (let* ((next (if (eq (char-after p) ?\t) (* (1+ (/ col tab-width)) tab-width) (1+ col)))
             (sky-end (max col (min next from))))
        (let ((fit (starlight-backdrop--fit (concat (starlight-backdrop--row y col sky-end see-through)
                                      (make-string (- next sky-end) ?\s))
                              nil)))
          (starlight-backdrop--overlay win p (1+ p) (car fit)
                      (when (> (cdr fit) 0)
                        (propertize " " 'display (list 'space :width (list (cdr fit)))))))
        (setq col next p (1+ p))))))

(defun starlight-backdrop--hide (win beg end)
  "Hide the blanks BEG..END of WIN (trailing blanks: the sky shows there),
one character at a time for the same reason as in `starlight-backdrop--cover'."
  (let ((p beg))
    (while (< p end)
      (starlight-backdrop--overlay win p (1+ p) "" nil)
      (setq p (1+ p)))))

(defun starlight-backdrop--draw (win)
  "Overlays for every visible row of WIN, reusing the last frame's."
  (setq starlight-backdrop--spare (nreverse starlight-backdrop--overlays) starlight-backdrop--overlays nil)
  (starlight-backdrop--draw-rows win)
  (mapc #'delete-overlay starlight-backdrop--spare)
  (setq starlight-backdrop--spare nil))

(defun starlight-backdrop--draw-rows (win)
  "Overlays for every visible row of WIN."
  (with-current-buffer (window-buffer win)
    (save-excursion
      (let* ((width (window-max-chars-per-line win))
             (height (window-body-height win))
             (hscroll (window-hscroll win))
             (see-through (null (starlight-backdrop--base)))
             (y 0))
        (goto-char (window-start win))
        (while (< y height)
          (let* ((bol (line-beginning-position)) (eol (line-end-position))
                 (text-start (progn (skip-chars-forward " \t" eol) (point)))
                 (first (current-column))
                 (text-end (progn (goto-char eol) (skip-chars-backward " \t" text-start) (point)))
                 (end (current-column))
                 (last-line (= eol (point-max)))
                 ;; Screen rows this line takes (more than 1 when it wraps).
                 (lines (if (or truncate-lines (< end width)) 1
                          (max 1 (count-screen-lines bol eol nil win))))
                 (tail nil))
            (if (= text-start eol)
                ;; Blank: sky over the whole row.
                (progn
                  (starlight-backdrop--hide win bol eol)
                  (setq tail (starlight-backdrop--row y hscroll (+ hscroll width) see-through)))
              (let ((from (max (- first 3) 0)) (to (+ end 3)))
                ;; The blank start of the line, up to 3 columns before the text.
                (when (and (= hscroll 0) (> from 0))
                  (starlight-backdrop--cover win bol text-start 0 from y see-through))
                ;; After the text: trailing blanks as sky, 3 plain columns, sky.
                (when (and (= lines 1) (< (- to hscroll) width))
                  (starlight-backdrop--hide win text-end eol)
                  (setq tail (concat (make-string 3 ?\s)
                                     (starlight-backdrop--row y to (+ hscroll width) see-through))))))
            (setq y (+ y lines))
            ;; Past the end of the buffer: whole rows of sky.
            (when last-line
              (let ((rows '()))
                (while (< y height)
                  (push (starlight-backdrop--row y hscroll (+ hscroll width) see-through) rows)
                  (setq y (1+ y)))
                (when rows
                  (let ((nl (if starlight-backdrop--row-height
                                (propertize "\n" 'line-height starlight-backdrop--row-height)
                              "\n")))
                    (setq tail (concat (or tail "") nl
                                       (mapconcat #'identity (nreverse rows) nl)))))))
            (when tail
              ;; The cursor stays at the end of the line, before the sky.
              (when (> (length tail) 0) (put-text-property 0 1 'cursor t tail))
              (starlight-backdrop--overlay win eol eol nil (car (starlight-backdrop--fit tail t))))
            ;; Every row as tall as a row of glyphs (see `starlight-backdrop--row-height').
            (when (and starlight-backdrop--row-height (not last-line))
              (starlight-backdrop--overlay win eol (1+ eol) nil nil starlight-backdrop--row-height))
            (if last-line (setq y height) (goto-char (1+ eol)))))))))

(defun starlight-backdrop--window ()
  "The window to draw in: the selected one, or the one the minibuffer is for."
  (let ((w (selected-window)))
    (if (window-minibuffer-p w) (minibuffer-selected-window) w)))

(defun starlight-backdrop--new-sky ()
  "A fresh sky for `starlight-backdrop-sky'."
  (let ((n (max 1 (min 7 starlight-backdrop-sky))))
    (setq starlight-backdrop--sky-n starlight-backdrop-sky
          starlight-backdrop--sky
          (starlight-core-new (random 2147483647)
                              (starlight-core-read-sky
                               (expand-file-name (format "starlight%d.bin" n)
                                                 starlight-backdrop-sky-directory))
                              n))))

(defun starlight-backdrop--tick (&optional redraw-only)
  "Advance the sky and redraw; with REDRAW-ONLY, just redraw.
Non-nil when something was drawn."
  (let ((win (starlight-backdrop--window)))
    (when (and win (window-live-p win) starlight-backdrop--sky)
      (let* ((now (float-time))
             (dt (if starlight-backdrop--last (- now starlight-backdrop--last) 0.0))
             (cols (window-max-chars-per-line win))
             (rows (window-body-height win))
             (base (starlight-backdrop--base))
             (moved redraw-only))
        (unless (eql starlight-backdrop--sky-n starlight-backdrop-sky)
          (starlight-backdrop--new-sky)
          (setq moved t))
        (unless redraw-only
          (setq starlight-backdrop--last now)
          (when (starlight-core-advance starlight-backdrop--sky dt starlight-backdrop-speed)
            (setq moved t)))
        (unless (and (= cols (starlight-core-cols starlight-backdrop--sky))
                     (= rows (starlight-core-rows starlight-backdrop--sky)))
          (starlight-core-resize starlight-backdrop--sky cols rows)
          (setq moved t))
        (when moved
          ;; No theme background: only the stars, over the terminal's own.
          (starlight-core-paint starlight-backdrop--sky (or base 0)
                                starlight-backdrop-intensity (null base)
                                starlight-backdrop--frame)
          (starlight-backdrop--check-glyphs win)
          (starlight-backdrop--draw win))
        moved))))

(defun starlight-backdrop--after-command ()
  "Redraw at once after each command, so the sky follows edits and scrolling."
  (condition-case err
      (starlight-backdrop--tick t)
    (error (message "starlight-backdrop: %S" err))))

(defvar starlight-backdrop-mode)

(defvar starlight-backdrop--busy 0.0
  "Seconds the last frame took to compute and show (Lisp plus redisplay).")

(defun starlight-backdrop--on-timer ()
  "Draw a frame, then schedule the next one.
The next frame waits at least as long as this one took, so the sky never
takes more than about half of Emacs's time, however slow the display is
(the Emacs app redraws far more slowly than a terminal). A frame is
skipped while keys are waiting, so typing always comes first."
  (setq starlight-backdrop--timer nil)
  (when starlight-backdrop-mode
    (let ((start (float-time)))
      (unless (input-pending-p)
        (condition-case err
            (when (starlight-backdrop--tick) (redisplay))
          (error (message "starlight-backdrop: %S" err))))
      (setq starlight-backdrop--busy (- (float-time) start))
      (setq starlight-backdrop--timer
            (run-with-timer (max (/ 1.0 starlight-backdrop-fps) starlight-backdrop--busy) nil
                            #'starlight-backdrop--on-timer)))))

;;;###autoload
(define-minor-mode starlight-backdrop-mode
  "The Starlight background around the text of the selected window."
  :global t
  :lighter nil
  (when starlight-backdrop--timer
    (cancel-timer starlight-backdrop--timer)
    (setq starlight-backdrop--timer nil))
  (remove-hook 'post-command-hook #'starlight-backdrop--after-command)
  (starlight-backdrop--clear)
  (clrhash starlight-backdrop--faces)
  (when starlight-backdrop-mode
    (starlight-backdrop--new-sky)
    (setq starlight-backdrop--frame (starlight-core-new-frame)
          starlight-backdrop--last nil
          starlight-backdrop--timer (run-with-timer 0 nil #'starlight-backdrop--on-timer))
    (add-hook 'post-command-hook #'starlight-backdrop--after-command)))

(provide 'starlight-backdrop)
;;; starlight-backdrop.el ends here
