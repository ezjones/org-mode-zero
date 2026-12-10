;;; org-golden-clock.el --- hygiene, the clock pin and its self-check, shared by the plan 7 golden drivers  -*- lexical-binding: t -*-
;; Load after `org'.  Drivers call (olc-pin Y M D H MIN) to pin "now", or rely on `olc-init' (done at load).
(require 'org)
(require 'cl-lib)
(require 'time-date)

;; Hygiene (as tools/org-golden.el).
(setq create-lockfiles () make-backup-files nil auto-save-default nil
      system-time-locale "C" org-startup-folded 'showeverything)

(defvar olc--fixed nil "The pinned instant, or nil before the first pin.")

(defun olc-pin (y mo d h mi)
  "Pin the clock to Y-MO-D H:MI UTC."
  (setq olc--fixed (encode-time (list 0 mi h d mo y nil nil t))))

(defun olc--nil-at (idxs args)
  "Replace a nil (or missing) time argument at each index in IDXS by the pinned instant."
  (let ((args (copy-sequence args)))
    (dolist (i idxs)
      (while (<= (length args) i) (setq args (append args (list nil))))
      (unless (nth i args) (setf (nth i args) olc--fixed)))
    args))

(defun olc--current-time (&rest _) olc--fixed)
(defun olc--org-today (&rest _)
  (time-to-days olc--fixed))

(advice-add 'current-time :override #'olc--current-time)
(advice-add 'org-today :override #'olc--org-today)
;; FUNCTION . indexes of its TIME arguments (nil means the real clock inside the C primitive).
(dolist (spec '((format-time-string 1) (decode-time 0) (time-subtract 0 1)
                (time-less-p 0 1) (time-convert 0) (float-time 0)))
  (let ((idxs (cdr spec)))
    (advice-add (car spec) :filter-args (lambda (args) (olc--nil-at idxs args)))))

;; Org asks y-or-n-p after 10 repeater shifts.
(advice-add 'y-or-n-p :override (lambda (&rest _) t))
(advice-add 'yes-or-no-p :override (lambda (&rest _) t))

(defun olc--check (what got want)
  (unless (equal got want)
    (message "clock pin FAILED: %s: got %S, want %S" what got want)
    (kill-emacs 3)))

(defun olc--selfcheck (y mo d h mi)
  "Assert every clock read Org makes returns the pinned instant."
  (olc-pin y mo d h mi)
  (let ((now olc--fixed))
    (olc--check "org-today" (org-today) (time-to-days now))
    (olc--check "format-time-string" (format-time-string "%F %R")
                (format "%04d-%02d-%02d %02d:%02d" y mo d h mi))
    (olc--check "decode-time" (cl-subseq (decode-time) 0 6) (list 0 mi h d mo y))
    (olc--check "time-less-p +1s" (time-less-p nil (time-add now 1)) t)
    (olc--check "time-less-p -1s" (time-less-p nil (time-subtract now 1)) nil)
    (olc--check "float-time" (float-time (time-subtract nil now)) 0.0)
    (olc--check "current-time" (current-time) now)
    (olc--check "org-current-time" (format-time-string "%F %R" (org-current-time))
                (format "%04d-%02d-%02d %02d:%02d" y mo d h mi))
    (olc--check "calendar-current-date" (calendar-current-date) (list mo d y))))

(defun olc-init ()
  "Self-check twice (2001-01-01 10:00, then 2026-11-21 14:03) and leave the clock at the latter."
  (require 'calendar)
  (olc--selfcheck 2001 1 1 10 0)
  (olc--selfcheck 2026 11 21 14 3))

(olc-init)
(provide 'org-golden-clock)
