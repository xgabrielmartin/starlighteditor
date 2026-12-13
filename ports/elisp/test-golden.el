;;; test-golden.el --- Golden-frame test for the Emacs Lisp core  -*- lexical-binding: t; -*-

;; Runs ../shared/cases.txt and compares every frame with ../shared/golden/
;; byte for byte (format: ../SPEC.md, "Golden frames").
;;
;;   emacs --batch -Q -l test-golden.el          (from this folder)
;;
;; Needs only Emacs 27.1 or newer. Exits with status 1 if a case differs.

(add-to-list 'load-path (file-name-directory (or load-file-name buffer-file-name)))
(require 'starlight-core)

(defvar test-golden--root
  (expand-file-name ".." (file-name-directory (or load-file-name buffer-file-name))))
(defvar test-golden--passed 0)
(defvar test-golden--failed 0)

(defun test-golden--read (path)
  (with-temp-buffer
    (insert-file-contents (expand-file-name path test-golden--root))
    (buffer-string)))

(defun test-golden--check (name got)
  (let ((ok (string= got (test-golden--read (format "shared/golden/%s.txt" name)))))
    (princ (format "%s%s\n" (if ok "ok   " "FAIL ") name))
    (if ok (setq test-golden--passed (1+ test-golden--passed))
      (setq test-golden--failed (1+ test-golden--failed)))))

;; hash01 test vectors: the first thing to check in a new port.
(test-golden--check
 "hash01"
 (mapconcat (lambda (v)
              (format "hash01(%d, %d, %d) = %.17g\n" (nth 0 v) (nth 1 v) (nth 2 v)
                      (apply #'starlight-core-hash01 v)))
            '((0 0 0) (1 0 0) (7 1 1) (7 2 1) (42 1000 16) (2147483647 123456789 903)
              (5 0 7) (5 1 7) (5 2 7) (99 1099511627775 1073741823))
            ""))

(defun test-golden--dump (c frame n)
  "`T' for cells left to the text, else ch/fg/bg."
  (let ((cols (plist-get c :cols)) (lines (plist-get c :lines)) (out (list (format "frame %d\n" n))))
    (dotimes (y (plist-get c :rows))
      (let* ((line (nth y lines))
             (span (if line (starlight-core-line-span line (plist-get c :tab)) '(0 . 0)))
             (row '()))
        (dotimes (x cols)
          (let ((i (+ (* y cols) x)))
            (push (if (and (>= x (car span)) (< x (cdr span))) "T"
                    (format "%04X/%06x/%06x" (aref (nth 0 frame) i) (aref (nth 1 frame) i) (aref (nth 2 frame) i)))
                  row)))
        (push (concat (mapconcat #'identity (nreverse row) " ") "\n") out)))
    (apply #'concat (nreverse out))))

(defun test-golden--run (c)
  (let* ((sky (starlight-core-new (plist-get c :seed)
                                   (starlight-core-read-sky
                                    (expand-file-name (format "shared/skies/starlight%d.bin" (plist-get c :sky))
                                                      test-golden--root))
                                   (plist-get c :sky)))
         (frame (starlight-core-new-frame))
         (snaps (plist-get c :snap))
         (out (list (format "case %s\n" (plist-get c :case)))))
    (starlight-core-resize sky (plist-get c :cols) (plist-get c :rows))
    (dotimes (k (car (last snaps)))
      (let ((n (1+ k)))
        (starlight-core-advance sky (/ 1.0 24) (plist-get c :speed))
        (when (memq n snaps)
          (starlight-core-paint sky (plist-get c :base) (plist-get c :intensity)
                                (= (plist-get c :transparent) 1) frame)
          (push (test-golden--dump c frame n) out))))
    (apply #'concat (nreverse out))))

(let ((c '()) (in-lines nil) (lines '()))
  (dolist (line (split-string (test-golden--read "shared/cases.txt") "\n"))
    (cond
     (in-lines
      (if (string= line "end")
          (progn
            (setq c (plist-put c :lines (nreverse lines)) in-lines nil lines '())
            (test-golden--check (plist-get c :case) (test-golden--run c))
            (setq c '()))
        (push line lines)))
     ((or (string= line "") (string-prefix-p "#" line)))
     ((string-match "\\`\\([^ ]+\\) *\\(.*\\)\\'" line)
      (let ((key (match-string 1 line)) (rest (match-string 2 line)))
        (pcase key
          ("case" (setq c (plist-put c :case rest)))
          ("kind" nil)
          ("size" (let ((wh (split-string rest)))
                    (setq c (plist-put c :cols (string-to-number (car wh))))
                    (setq c (plist-put c :rows (string-to-number (cadr wh))))))
          ("base" (setq c (plist-put c :base (string-to-number rest 16))))
          ("snap" (setq c (plist-put c :snap (mapcar #'string-to-number (split-string rest)))))
          ("lines" (setq in-lines t))
          (_ (setq c (plist-put c (intern (concat ":" key)) (string-to-number rest))))))))))

(princ (format "%d passed, %d failed\n" test-golden--passed test-golden--failed))
(kill-emacs (if (= test-golden--failed 0) 0 1))
