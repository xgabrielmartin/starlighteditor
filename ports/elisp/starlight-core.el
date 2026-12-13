;;; starlight-core.el --- The Starlight background, as pure Emacs Lisp  -*- lexical-binding: t; -*-

;; Copyright (c) 2026 Helsing. MIT license (see ../LICENSE).

;;; Commentary:

;; WHAT THIS FILE NEEDS TO WORK IN EMACS
;;
;; * Emacs 27.1 or newer, and cl-lib (which ships with Emacs). Tested on
;;   Emacs 31.1.
;; * The sky photos: ../shared/skies/starlight1.bin .. starlight7.bin
;;   (168 x 112 pixels, raw RGB bytes, 56448 bytes each). Read one with
;;   `starlight-core-read-sky' and hand it to `starlight-core-new'.
;; * Nothing to compile: no modules, no packages from ELPA. It runs in
;;   terminal Emacs (emacs -nw), in the GUI and in batch mode (that is how
;;   the golden test runs).
;; * This file only computes frames; it draws nothing.
;;   `starlight-backdrop.el' is the minor mode that puts the sky on screen.
;;
;; WHAT IT DOES
;;
;; Each frame it fills one cell per position of a COLS x ROWS grid: a
;; character and two #xRRGGBB colours, saying what goes *behind* the text
;; (a still nebula, twinkling stars and now and then a shower of shooting
;; stars). `starlight-core-line-span' says which columns of a line the
;; editor keeps for its own text (the line rule); everything else is
;; background. The rules are in ../SPEC.md, and test-golden.el in this
;; folder checks this file against the same golden frames as the C, C++,
;; Lua and Rust ports.
;;
;; USE
;;
;;   (let ((sky (starlight-core-new seed (starlight-core-read-sky file) n)))
;;     (starlight-core-resize sky cols rows)
;;     ;; every 1/24 s:
;;     (when (starlight-core-advance sky dt speed)            ; t: it moved
;;       (starlight-core-paint sky base intensity transparent frame)))
;;
;; N is the sky 1..7. FRAME is from `starlight-core-new-frame': three
;; vectors CH, FG and BG, indexed by y * cols + x. BASE is the theme
;; background as #xRRGGBB; speed and intensity are levels 1..10;
;; TRANSPARENT non-nil means the terminal's own background shows, so only
;; the stars are painted (no nebula wash).
;;
;; All arithmetic follows the spec in IEEE doubles (Emacs floats) and exact
;; integers, in the same order as the other ports, so the frames match
;; them bit for bit. A resize rebuilds the field (a few tens of ms for a
;; large window, byte-compiled).

;;; Code:

(require 'cl-lib)

;; ================================================================ helpers

(defconst starlight-core--strength [0.05 0.09 0.14 0.20 0.27 0.35 0.45 0.57 0.75 1.0])

(defsubst starlight-core--level (level)
  "LEVEL clamped to 1..10, as a 0-based index."
  (1- (max 1 (min 10 (floor level)))))

(defun starlight-core-strength (level)
  "Intensity LEVEL 1..10 as a blend strength 0.05..1."
  (aref starlight-core--strength (starlight-core--level level)))

(defsubst starlight-core--clamp (v lo hi)
  (cond ((< v lo) lo) ((> v hi) hi) (t v)))

(defsubst starlight-core--round (v)
  "The spec's round: floor (V + 0.5)."
  (floor (+ v 0.5)))

(defsubst starlight-core--lerp (a b tt)
  (+ a (* (- b a) tt)))

(defun starlight-core-mix (a b tt)
  "Blend #xRRGGBB colours A and B; TT is clamped to 0..1."
  (let ((tt (max 0.0 (min 1.0 (float tt))))
        (out 0))
    (dolist (shift '(16 8 0) out)
      (let ((x (logand (ash a (- shift)) 255))
            (y (logand (ash b (- shift)) 255)))
        (setq out (+ out (ash (starlight-core--round (+ x (* (float (- y x)) tt))) shift)))))))

(defconst starlight-core--p 67108859)

(defun starlight-core--hmix (h)
  (let ((p starlight-core--p))
    (setq h (mod h p))
    (setq h (mod (+ (* h h) 11) p))
    (setq h (mod (+ (* h 40503) (/ h 4093) 7) p))
    (mod (+ (* h h) 23) p)))

(defun starlight-core-hash01 (seed a b)
  "The one random source: SEED, A and B (non-negative integers) to [0, 1)."
  (/ (float (starlight-core--hmix
             (+ (starlight-core--hmix (+ (starlight-core--hmix seed) a)) (* b 977) 1)))
     starlight-core--p))

(defun starlight-core-new-frame ()
  "A frame to paint into: (CH FG BG) vectors, filled by the paint call."
  (list (make-vector 0 32) (make-vector 0 0) (make-vector 0 0)))

;; ================================================================ tables

(defconst starlight-core--speed [0.10 0.20 0.35 0.50 0.70 1.0 1.3 1.7 2.2 3.0])
(defconst starlight-core--tau 6.283185307179586)
(defconst starlight-core--lv 9)
(defconst starlight-core--lift 0.18)
(defconst starlight-core--trail 4)
(defconst starlight-core--big-gap 8)
(defconst starlight-core--star-gap 2)
(defconst starlight-core--min-gap 21)
(defconst starlight-core--first-at 6)
(defconst starlight-core--flare-fall 3)
(defconst starlight-core--size-below [0.05 0.22 0.50 0.992])
(defconst starlight-core--size-bands [(7 . 9) (6 . 8) (4 . 6) (3 . 5) (2 . 3) (0 . 2)])
(defconst starlight-core--braille [#x2801 #x2802 #x2804 #x2840 #x2808 #x2810 #x2820 #x2880])
(defconst starlight-core--sized [#x2E #x00B7 #x2219 #x2022])      ; . · ∙ •
(defconst starlight-core--giant [#x2727 #x2606 #x2726 #x2605 #x2734]) ; ✧ ☆ ✦ ★ ✴
(defconst starlight-core--head #x2726)
(defconst starlight-core--trail-glyphs [#x2022 #x2219 #x00B7 #x2E]) ; • ∙ · .
(defconst starlight-core--green-kind [5 7 8 3 5 8 8 7 8])

(defconst starlight-core--colors
  [[#x4a0b1b #x6e1129 #x931a38 #xb8284a #xdd4a66 #xf58a9c]   ; red
   [#x6b4d0c #x9a7213 #xc79a1c #xe6b930 #xf7d25f #xfff0b3]   ; gold
   [#x14214f #x1d3377 #x2b4aa3 #x3f66d0 #x6b91ee #xa9c2ff]   ; blue
   [#x4a4a55 #x7b7b88 #xa9a9b6 #xd2d2dc #xeeeef5 #xffffff]   ; white
   [#x2e1058 #x44198a #x5e2cb8 #x7a4fd9 #x9d7cf0 #xc8b4ff]   ; violet
   [#x123a1c #x1b5a2a #x2a8040 #x45a85c #x71cc86 #xaef0bd]   ; green
   [#x0a4a66 #x0c6e96 #x1294c4 #x2cb8ea #x6fd6ff #xbdeeff]   ; cyan
   [#x16604f #x23917b #x3cc2a6 #x62e6c6 #x9bf7de #xd4fff2]   ; teal
   [#x0b4647 #x106d6f #x1a9a9a #x2ec4c0 #x63e3dc #xb0f7f2]]) ; sea

(defconst starlight-core-glyphs
  (append starlight-core--braille starlight-core--sized starlight-core--giant
          starlight-core--trail-glyphs (list starlight-core--head) nil)
  "Every character the sky draws besides the space: a front end can check
that its font shows each in one column.")

(defconst starlight-core--ramp
  (let ((ramp (make-vector 9 nil)))
    (dotimes (k 9)
      (let ((row (make-vector starlight-core--lv 0))
            (stops (aref starlight-core--colors k)))
        (dotimes (i starlight-core--lv)
          (let* ((pos (* (/ (float i) (1- starlight-core--lv)) 5))
                 (j (min (floor pos) 4)))
            (aset row i (starlight-core-mix (aref stops j) (aref stops (1+ j)) (- pos j)))))
        (aset ramp k row)))
    ramp)
  "RAMP[kind][shade]: 9 shades per star colour, made from its 6 stops.")

(defconst starlight-core--trail-a (aref (aref starlight-core--ramp 6) 6))
(defconst starlight-core--trail-b (aref (aref starlight-core--colors 3) 5))

;; ================================================================ the sky

(defun starlight-core-read-sky (file)
  "The bytes of sky photo FILE (a starlightN.bin) as a unibyte string."
  (with-temp-buffer
    (set-buffer-multibyte nil)
    (insert-file-contents-literally file)
    (buffer-string)))

(cl-defstruct (starlight-core--star (:constructor starlight-core--star-make)
                                    (:copier nil))
  x y mag size kind dot rate p1 p2)

(cl-defstruct (starlight-core (:constructor starlight-core--make) (:copier nil))
  seed photo core stars-only green-only
  (cols 0) (rows 0)
  rgb            ; vector: the photo colour of each cell, #xRRGGBB
  stars steps flare
  meteors trails
  (spawned 0) last-meteor (time 0.0)
  bg-key bg)     ; cache of the painted nebula

(defun starlight-core-new (seed photo sky)
  "A Starlight sky. SEED: integer; PHOTO: from `starlight-core-read-sky';
SKY: 1..7 (1 has a bright core, 3 is stars on black, 6 green stars only)."
  (starlight-core--make
   :seed (mod (floor seed) 2147483648) :photo photo
   :core (= sky 1) :stars-only (= sky 3) :green-only (= sky 6)
   :rgb [] :stars [] :steps [] :flare []
   :last-meteor (- starlight-core--first-at starlight-core--min-gap)))

(defsubst starlight-core--px (photo i j c)
  (let ((at (+ (* (+ (* j 168) i) 3) c)))
    (if (< at (length photo)) (aref photo at) 0)))

(defun starlight-core--photo-at (s x y)
  "The photo under cell X, Y as a list of three floats: it covers the
screen, and a cell is 1 wide and 2 tall."
  (let* ((photo (starlight-core-photo s))
         (win-w (float (starlight-core-cols s)))
         (win-h (float (* 2 (starlight-core-rows s))))
         (scale (max (/ win-w 168) (/ win-h 112)))
         (u (+ (/ (+ x 0.5) scale) (/ (- 168 (/ win-w scale)) 2)))
         (v (+ (/ (* 2 (+ y 0.5)) scale) (/ (- 112 (/ win-h scale)) 2)))
         (u (starlight-core--clamp (- u 0.5) 0 (- 168 1.001)))
         (v (starlight-core--clamp (- v 0.5) 0 (- 112 1.001)))
         (iu (floor u)) (iv (floor v))
         (fu (- u iu)) (fv (- v iv))
         (out '()))
    (dolist (c '(2 1 0) out)
      (push (starlight-core--lerp
             (starlight-core--lerp (starlight-core--px photo iu iv c)
                                   (starlight-core--px photo (1+ iu) iv c) fu)
             (starlight-core--lerp (starlight-core--px photo iu (1+ iv) c)
                                   (starlight-core--px photo (1+ iu) (1+ iv) c) fu)
             fv)
            out))))

(defsubst starlight-core--lum (c)
  (+ (* 0.2126 (nth 0 c)) (* 0.7152 (nth 1 c)) (* 0.0722 (nth 2 c))))

(defconst starlight-core--cloud-at [(10 . 60) (295 . 55) (232 . 38) (188 . 32)])

(defun starlight-core--clouds (rgb)
  "How much nebula colour RGB holds (the sum of the four clouds)."
  (let* ((r (nth 0 rgb)) (g (nth 1 rgb)) (b (nth 2 rgb))
         (hi (max r g b)) (lo (min r g b))
         (d (- hi lo))
         (hue (cond ((<= d 0) 230)
                    ((= hi r) (* 60 (mod (/ (- g b) d) 6.0)))
                    ((= hi g) (* 60 (+ (/ (- b r) d) 2)))
                    (t (* 60 (+ (/ (- r g) d) 4)))))
         (w (make-vector 4 0.0))
         (total 0)
         (strength (expt (starlight-core--clamp (/ (starlight-core--lum rgb) 95) 0 1) 0.6)))
    (dotimes (j 4)
      (let* ((at (aref starlight-core--cloud-at j))
             (gap (abs (- hue (car at)))))
        (aset w j (max (- 1 (/ (min gap (- 360 gap)) (float (cdr at)))) 0))
        (setq total (+ total (aref w j)))))
    (if (<= total 0) strength
      (let ((sum 0))
        (dotimes (j 4)
          (setq sum (+ sum (* (/ (aref w j) total) strength))))
        sum))))

(defun starlight-core--rgb8 (c)
  (+ (* (starlight-core--clamp (starlight-core--round (nth 0 c)) 0 255) 65536)
     (* (starlight-core--clamp (starlight-core--round (nth 1 c)) 0 255) 256)
     (starlight-core--clamp (starlight-core--round (nth 2 c)) 0 255)))

(defun starlight-core--build-field (s)
  "One pass over the cells, row by row: the nebula and the stars."
  (let* ((cols (starlight-core-cols s)) (rows (starlight-core-rows s))
         (seed (starlight-core-seed s))
         (core (starlight-core-core s))
         (stars-only (starlight-core-stars-only s))
         (rgbs (make-vector (* cols rows) 0))
         (stars '())
         (aspect (/ (* 2.0 rows) (max cols 1))))
    (dotimes (y rows)
      (dotimes (x cols)
        (let* ((idx (+ (* y cols) x))
               (px (- (/ (+ x 0.5) cols) 0.5))
               (py (* (- (/ (+ y 0.5) rows) 0.5) aspect))
               (dx (/ (- px 0.03) 0.15))
               (dy (/ (+ py 0.01) (min 0.15 (* 0.40 aspect))))
               (dc (sqrt (+ (* dx dx) (* dy dy))))
               (rgb (starlight-core--photo-at s x y))
               (hollow (if core (exp (- (* dc dc dc)))
                         (starlight-core--clamp (/ (- (starlight-core--lum rgb) 35) 90) 0 1)))
               (p (if stars-only 0.20
                    (+ 0.15 (* 0.16 (min (starlight-core--clouds rgb) 1)) (* 0.14 hollow))))
               (u1 (starlight-core-hash01 seed idx 1)))
          (aset rgbs idx (starlight-core--rgb8 rgb))
          (when (< u1 p)
            (let* ((u2 (starlight-core-hash01 seed idx 2))
                   (u3 (starlight-core-hash01 seed idx 3))
                   (u4 (starlight-core-hash01 seed idx 4))
                   (mag (starlight-core--clamp (+ (expt u2 2.3) (* 0.30 hollow u2)) 0 1))
                   (size 0)
                   dot)
              (while (and (< size 4) (not (< mag (aref starlight-core--size-below size))))
                (setq size (1+ size)))
              (when (and (= size 4) (> (starlight-core-hash01 seed idx 18) 0.30))
                (setq size 3))
              (setq dot (mod (floor (* (starlight-core-hash01 seed idx 16) 8)) 8))
              (when (and (< u3 0.09) (> mag 0.20))
                (setq size 5)
                (let ((big (/ (- mag 0.20) (- 1 0.20))))
                  (setq dot (min (floor (+ (* big 3) (* (starlight-core-hash01 seed idx 17) 2))) 4))))
              ;; Star colour: white and blue gather in the glow, red outside.
              (let* ((h hollow)
                     (w (vector (+ (* 0.24 (- 1 h)) (* 0.04 h)) 0.07 (+ 0.14 (* 0.60 h))
                                (+ 0.06 (* 0.18 h)) 0.15 (+ (* 0.07 (- 1 h)) (* 0.02 h))
                                (+ 0.08 (* 0.08 h)) (+ 0.07 (* 0.08 h)) (+ 0.07 (* 0.08 h))))
                     (total 0) (acc 0) (kind 3))
                (dotimes (k 9) (setq total (+ total (aref w k))))
                (catch 'found
                  (dotimes (k 9)
                    (setq acc (+ acc (/ (aref w k) total)))
                    (when (<= u4 acc)
                      (setq kind k)
                      (throw 'found nil))))
                (when (starlight-core-green-only s)
                  (setq kind (aref starlight-core--green-kind kind)))
                (let* ((lohi (aref starlight-core--size-bands size))
                       (lo (car lohi)) (hi (cdr lohi))
                       (band (min (+ lo (floor (* (starlight-core-hash01 seed idx 10) (+ (- hi lo) 1)))) hi)))
                  (push (starlight-core--star-make
                         :x x :y y :mag mag :size size :kind kind :dot dot
                         :rate (* (starlight-core--lerp 0.12 1.07 (expt (/ band 9.0) 1.15))
                                  (starlight-core--lerp 0.7 1.3 (starlight-core-hash01 seed idx 11)))
                         :p1 (* (starlight-core-hash01 seed idx 12) starlight-core--tau)
                         :p2 (* (starlight-core-hash01 seed idx 13) starlight-core--tau))
                        stars))))))))
    (setq stars (nreverse stars))
    ;; Spread big stars: no two within BIG_GAP columns on a row. Stars are in
    ;; row order, so only the last kept big star of the row counts.
    (unless core
      (let ((row -1) (last 0))
        (dolist (st stars)
          (when (>= (starlight-core--star-size st) 4)
            (if (and (= (starlight-core--star-y st) row)
                     (< (- (starlight-core--star-x st) last) starlight-core--big-gap))
                (setf (starlight-core--star-size st) 1
                      (starlight-core--star-mag st)
                      (min (starlight-core--star-mag st) (aref starlight-core--size-below 1)))
              (setq row (starlight-core--star-y st) last (starlight-core--star-x st)))))))
    ;; Space out: on the plain black sky no star sits right next to a kept one.
    (when stars-only
      (let ((kept '()))
        (dolist (st stars)
          (let ((prev (car kept)))
            (when (or (not prev) (/= (starlight-core--star-y prev) (starlight-core--star-y st))
                      (>= (- (starlight-core--star-x st) (starlight-core--star-x prev))
                          starlight-core--star-gap))
              (push st kept))))
        (setq stars (nreverse kept))))
    (setf (starlight-core-rgb s) rgbs
          (starlight-core-stars s) (vconcat stars)
          (starlight-core-steps s) (make-vector (length stars) 0)
          (starlight-core-flare s) (make-vector (length stars) 0.0)
          (starlight-core-bg-key s) nil)))

(defun starlight-core-resize (s cols rows)
  "Build a new star field for COLS x ROWS."
  (setf (starlight-core-cols s) (max (floor cols) 0)
        (starlight-core-rows s) (max (floor rows) 0)
        (starlight-core-meteors s) nil
        (starlight-core-trails s) nil)
  (starlight-core--build-field s))

(defun starlight-core--star-level (st tm flare)
  (let* ((tau starlight-core--tau)
         (rate (starlight-core--star-rate st))
         (mag (starlight-core--star-mag st))
         (tw (* (+ 0.5 (* 0.5 (sin (+ (* tau rate tm) (starlight-core--star-p1 st)))
                          (sin (+ (* tau 0.41 rate tm) (starlight-core--star-p2 st)))))
                1.25))
         (tw (starlight-core--clamp tw 0 1))
         (flicker (* (- tw 0.5) 2 0.38 (+ 0.30 (* 0.70 (sqrt mag))))))
    (starlight-core--clamp (+ (* mag 0.62) 0.12 flicker (* 0.55 flare)) 0 1)))

;; ================================================================ meteors

;; A meteor is a vector [START PATH SPEED S]; PATH is a vector of (X . Y).

(defun starlight-core--path (s x0 y0 across right)
  "One cell per row, ACROSS columns sideways, until it leaves the screen."
  (let ((path '()) (i 0) (y y0) (done nil))
    (while (and (not done) (< y (starlight-core-rows s)))
      (let ((x (if right (+ x0 (* i across)) (- x0 (* i across)))))
        (if (or (< x 0) (>= x (starlight-core-cols s)))
            (setq done t)
          (push (cons x y) path)
          (setq i (1+ i) y (1+ y)))))
    (vconcat (nreverse path))))

(defun starlight-core--plan (s n right)
  "Plan meteor N; nil if it would be shorter than 3 cells."
  (let ((cols (starlight-core-cols s)) (rows (starlight-core-rows s))
        (seed (starlight-core-seed s)))
    (unless (or (< cols 4) (< rows 3))
      (let* ((span (+ (- 6 2) 1))
             (across (+ 2 (mod (floor (* (starlight-core-hash01 seed n 5) span)) span)))
             (x0 (mod (floor (* (starlight-core-hash01 seed n 2) cols)) cols))
             (y0 (floor (* (starlight-core-hash01 seed n 6) (max (floor rows 3) 1))))
             (path (starlight-core--path s x0 y0 across right)))
        (when (< (length path) 3)
          ;; Too near the edge it heads for: start from the other side.
          (let ((off (floor (* (starlight-core-hash01 seed n 3) cols 0.4))))
            (setq path (starlight-core--path s (if right off (- cols 1 off)) y0 across right))))
        (when (>= (length path) 3)
          (vector 0 path (starlight-core--lerp 5.5 7.0 (starlight-core-hash01 seed n 4)) 0.0))))))

(defun starlight-core--start-shower (s tm)
  (let* ((seed (starlight-core-seed s)) (wave (starlight-core-spawned s))
         (count (if (< (starlight-core-hash01 seed wave 900) 0.35) 3 2))
         (first-right (< (starlight-core-hash01 seed wave 901) 0.5))
         (start tm))
    (dotimes (k count)
      (let ((n (starlight-core-spawned s)) (right first-right))
        (setf (starlight-core-spawned s) (1+ n))
        (unless (or (= k 0) (< (starlight-core-hash01 seed n 902) 0.5))
          (setq right (not first-right)))
        (let ((m (starlight-core--plan s n right)))
          (when m
            (aset m 0 start)
            (setf (starlight-core-meteors s) (append (starlight-core-meteors s) (list m)))))
        (setq start (+ start (starlight-core--lerp 0.15 1.1 (starlight-core-hash01 seed n 903))))))))

(defun starlight-core--move-meteors (s dt)
  (let ((tm (starlight-core-time s)) (trail starlight-core--trail) (trails '()))
    (dolist (m (starlight-core-meteors s))
      (when (>= tm (aref m 0)) (aset m 3 (+ (aref m 3) (* (aref m 2) dt)))))
    (setf (starlight-core-meteors s)
          (cl-remove-if-not (lambda (m) (< (floor (aref m 3)) (+ (length (aref m 1)) trail)))
                            (starlight-core-meteors s)))
    (when (and (null (starlight-core-meteors s))
               (>= (- tm (starlight-core-last-meteor s)) starlight-core--min-gap))
      (setf (starlight-core-last-meteor s) tm)
      (starlight-core--start-shower s tm))
    (let ((flare (starlight-core-flare s)) (fall (* starlight-core--flare-fall dt)))
      (dotimes (i (length flare))
        (aset flare i (max (- (aref flare i) fall) 0)))
      (dolist (m (starlight-core-meteors s))
        (when (>= tm (aref m 0))
          (let* ((step (floor (aref m 3))) (path (aref m 1)) (len (length path)))
            (dotimes (back (1+ trail))
              (let ((at (- step back)))
                (when (and (>= at 0) (< at len))
                  (let ((cell (aref path at)))
                    (push (if (= back 0)
                              (vector (car cell) (cdr cell) starlight-core--head 1)
                            (vector (car cell) (cdr cell)
                                    (aref starlight-core--trail-glyphs (1- back))
                                    (- 1 (/ back (float (1+ trail))))))
                          trails)))))
            (when (and (>= step 0) (< step len))
              ;; Stars the head passes flare up.
              (let ((head (aref path step)) (stars (starlight-core-stars s)))
                (dotimes (j (length stars))
                  (let ((st (aref stars j)))
                    (when (and (= (starlight-core--star-y st) (cdr head))
                               (<= (abs (- (starlight-core--star-x st) (car head))) 1))
                      (aset flare j 1))))))))))
    (setf (starlight-core-trails s) (nreverse trails))))

;; ================================================================ advance, paint

(defun starlight-core-advance (s dt speed-level)
  "Move the sky on by DT wall seconds at SPEED-LEVEL 1..10.
Returns non-nil when anything changed on screen."
  (let* ((dt (* (min dt 0.25) (aref starlight-core--speed (starlight-core--level speed-level))))
         (changed nil))
    (setf (starlight-core-time s) (+ (starlight-core-time s) dt))
    (setq changed (and (starlight-core-trails s) t))
    (starlight-core--move-meteors s dt)
    (when (starlight-core-trails s) (setq changed t))
    (let* ((steps (starlight-core-steps s)) (flare (starlight-core-flare s))
           (stars (starlight-core-stars s)) (tm (starlight-core-time s))
           (top (1- starlight-core--lv)) (lift starlight-core--lift))
      (dotimes (i (length stars))
        (let* ((level (starlight-core--star-level (aref stars i) tm (aref flare i)))
               (want (starlight-core--clamp
                      (starlight-core--round (* (+ lift (* (- 1 lift) level)) top)) 1 top))
               (have (aref steps i)))
          ;; Sticky: move only on a clear change, or to the very top.
          (when (and (or (= want 0) (= want top) (>= (abs (- want have)) 2))
                     (/= want have))
            (aset steps i want)
            (setq changed t)))))
    changed))

(defun starlight-core--glyph (st)
  (let ((size (starlight-core--star-size st)) (dot (starlight-core--star-dot st)))
    (cond ((= size 0) (aref starlight-core--braille (mod dot 8)))
          ((= size 5) (aref starlight-core--giant (mod dot 5)))
          (t (aref starlight-core--sized (1- size))))))

(defun starlight-core-paint (s base intensity-level transparent frame)
  "Fill FRAME (from `starlight-core-new-frame') with the sky.
BASE: theme background #xRRGGBB. TRANSPARENT: only the stars, no wash."
  (let* ((st (starlight-core-strength intensity-level))
         (stars-only (starlight-core-stars-only s))
         (wash (if (or transparent stars-only) 0 st))
         (bright (min (* st 1.6) 1))
         (black (and stars-only (not transparent)))
         (cols (starlight-core-cols s))
         (n (* cols (starlight-core-rows s)))
         (key (list base wash black n)))
    (unless (= (length (nth 0 frame)) n)
      (setcar frame (make-vector n 32))
      (setcar (cdr frame) (make-vector n 0))
      (setcar (cddr frame) (make-vector n 0)))
    ;; The still nebula (cached: it only changes with base and intensity).
    (unless (equal key (starlight-core-bg-key s))
      (let ((bg (make-vector n 0)) (rgb (starlight-core-rgb s)))
        (dotimes (i n)
          (aset bg i (if black 0 (starlight-core-mix base (aref rgb i) wash))))
        (setf (starlight-core-bg s) bg (starlight-core-bg-key s) key)))
    (let ((och (nth 0 frame)) (ofg (nth 1 frame)) (obg (nth 2 frame))
          (bg (starlight-core-bg s))
          (stars (starlight-core-stars s)) (steps (starlight-core-steps s)))
      (fillarray och 32)
      (dotimes (i n)
        (let ((c (aref bg i))) (aset ofg i c) (aset obg i c)))
      (dotimes (j (length stars))
        (let ((step (aref steps j)))
          (when (> step 0)
            (let* ((star (aref stars j))
                   (i (+ (* (starlight-core--star-y star) cols) (starlight-core--star-x star))))
              (aset och i (starlight-core--glyph star))
              (aset ofg i (starlight-core-mix
                           (aref obg i)
                           (aref (aref starlight-core--ramp (starlight-core--star-kind star)) step)
                           bright))))))
      ;; Shooting stars: white-hot head, cooling trail.
      (dolist (tr (starlight-core-trails s))
        (let* ((i (+ (* (aref tr 1) cols) (aref tr 0))) (v (aref tr 3))
               (hot (starlight-core-mix starlight-core--trail-a starlight-core--trail-b
                                        (min (* v 1.25) 1))))
          (aset och i (aref tr 2))
          (aset ofg i (starlight-core-mix (aref obg i) hot
                                          (min (* (+ 0.25 (* v 1.1)) (max bright 0.6)) 1))))))))

;; ================================================================ line rule

(defun starlight-core-solid-span (first end)
  "The solid span [FROM, TO) of a line whose text runs from column FIRST to
column END (just after its last character). Background shows outside it."
  (cons (max (- first 3) 0) (+ end 3)))

(defconst starlight-core--wide
  '((#x1100 . #x115F) (#x2E80 . #x303E) (#x3041 . #x33FF) (#x3400 . #x4DBF) (#x4E00 . #x9FFF)
    (#xA000 . #xA4CF) (#xAC00 . #xD7A3) (#xF900 . #xFAFF) (#xFE30 . #xFE4F) (#xFF00 . #xFF60)
    (#xFFE0 . #xFFE6) (#x1F300 . #x1F64F) (#x1F900 . #x1F9FF) (#x20000 . #x3FFFD)))

(defun starlight-core-char-width (c)
  "Display width of character C under the spec's simple rule (not tabs)."
  (if (cl-some (lambda (r) (and (>= c (car r)) (<= c (cdr r)))) starlight-core--wide) 2 1))

(defun starlight-core-line-span (line width)
  "The solid span (FROM . TO) of string LINE, tabs every WIDTH columns.
A blank line gives (0 . 0). Inside Emacs, prefer `current-column'
and `starlight-core-solid-span'."
  (let ((tw (max (or width 4) 1)) (col 0) (first nil) (end 0))
    (dolist (c (string-to-list line))
      (let ((w (if (= c ?\t) (- tw (% col tw)) (starlight-core-char-width c))))
        (unless (memq c '(?\s ?\t))
          (unless first (setq first col))
          (setq end (+ col w)))
        (setq col (+ col w))))
    (if first (starlight-core-solid-span first end) (cons 0 0))))

(provide 'starlight-core)
;;; starlight-core.el ends here
