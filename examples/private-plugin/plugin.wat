;; The sample private plugin (docs/private-plugins.md), as WebAssembly text.
;;
;; A plugin calls nothing. StarOrg Codex hands it one event at a time, as JSON, and it answers
;; with a list of actions, also JSON. This one counts what happens in the game:
;;
;;   start        "Sharing" off: says "off" and does nothing more. On: says "waiting" and asks
;;                for the number it saved the last time. With its own option "Start at zero" on
;;                it does not ask, and begins with 0.
;;   store_value  the saved number: adds it. When there is one, says "connected".
;;   log_events   adds the events in it, says "connected" and saves the new number.
;;   link         the user said yes to starorg-codex://plugin/com.example.logcounter/add?count=5:
;;                adds that number, says "connected" and saves the new one.
;;
;; The state it says is what its page in Settings shows. With "connected" it also gives the number
;; to its live value "events", which the widget in content/panels shows. A real plugin is written in
;; a language that can read JSON; this one looks for the few pieces of text it needs.
(module
  (memory (export "memory") 2)

  ;; What it looks for and what it answers. The numbers below are the places of these texts.
  (data (i32.const 16) "\"sharing\":true")
  (data (i32.const 32) "\"t\":\"log_events\"")
  (data (i32.const 48) "\"t\":\"store_value\"")
  (data (i32.const 80) "\"kind\":\"")
  (data (i32.const 96) "\"value\":\"")
  (data (i32.const 112) "[{\"t\":\"status\",\"state\":\"off\"}]")
  (data (i32.const 144) "[{\"t\":\"status\",\"state\":\"waiting\"},{\"t\":\"store_get\",\"id\":1,\"key\":\"events\"}]")
  (data (i32.const 224) "\"from_zero\":true")
  (data (i32.const 256) "[{\"t\":\"status\",\"state\":\"connected\"},{\"t\":\"value_set\",\"values\":[{\"name\":\"events\",\"v\":")
  (data (i32.const 384) "}]},{\"t\":\"store_set\",\"key\":\"events\",\"value\":\"")
  (data (i32.const 448) "\"}]")
  (data (i32.const 464) "\"t\":\"link\"")
  (data (i32.const 480) "\"count\":")

  ;; The answer with the number in it is put together here.
  (global $answer i32 (i32.const 4096))
  (global $to (mut i32) (i32.const 4096))
  ;; Blocks for the host start at 64 KiB. With none in use the next one starts there again.
  (global $next (mut i32) (i32.const 65536))
  (global $used (mut i32) (i32.const 0))

  (global $started (mut i32) (i32.const 0))
  (global $sharing (mut i32) (i32.const 0))
  (global $count (mut i32) (i32.const 0))

  ;; Room for an event. 0 says no: the memory did not grow.
  (func (export "so_alloc") (param $len i32) (result i32)
    (local $at i32) (local $more i32)
    (local.set $at (global.get $next))
    (local.set $more
      (i32.sub
        (i32.add (i32.shr_u (i32.add (local.get $at) (local.get $len)) (i32.const 16)) (i32.const 1))
        (memory.size)))
    (if (i32.gt_s (local.get $more) (i32.const 0))
      (then (if (i32.eq (memory.grow (local.get $more)) (i32.const -1))
        (then (return (i32.const 0))))))
    (global.set $next (i32.add (local.get $at) (local.get $len)))
    (global.set $used (i32.add (global.get $used) (i32.const 1)))
    (local.get $at))

  ;; Also called for an answer, which is no block of ours.
  (func (export "so_free") (param $at i32) (param $len i32)
    (if (i32.lt_u (local.get $at) (i32.const 65536)) (then (return)))
    (global.set $used (i32.sub (global.get $used) (i32.const 1)))
    (if (i32.eqz (global.get $used))
      (then (global.set $next (i32.const 65536)))))

  ;; The place right after the first $what in $at..$end, or 0.
  (func $after (param $at i32) (param $end i32) (param $what i32) (param $len i32) (result i32)
    (local $i i32)
    (block $none
      (loop $place
        (br_if $none (i32.gt_u (i32.add (local.get $at) (local.get $len)) (local.get $end)))
        (local.set $i (i32.const 0))
        (block $differs
          (loop $byte
            (br_if $differs
              (i32.ne
                (i32.load8_u (i32.add (local.get $at) (local.get $i)))
                (i32.load8_u (i32.add (local.get $what) (local.get $i)))))
            (local.set $i (i32.add (local.get $i) (i32.const 1)))
            (br_if $byte (i32.lt_u (local.get $i) (local.get $len))))
          (return (i32.add (local.get $at) (local.get $len))))
        (local.set $at (i32.add (local.get $at) (i32.const 1)))
        (br $place)))
    (i32.const 0))

  ;; The number whose digits start at $at; at most 9 of them are read.
  (func $number (param $at i32) (result i32)
    (local $n i32) (local $digit i32) (local $left i32)
    (local.set $left (i32.const 9))
    (block $done
      (loop $next_digit
        (br_if $done (i32.eqz (local.get $left)))
        (local.set $digit (i32.sub (i32.load8_u (local.get $at)) (i32.const 48)))
        (br_if $done (i32.gt_u (local.get $digit) (i32.const 9)))
        (local.set $n (i32.add (i32.mul (local.get $n) (i32.const 10)) (local.get $digit)))
        (local.set $at (i32.add (local.get $at) (i32.const 1)))
        (local.set $left (i32.sub (local.get $left) (i32.const 1)))
        (br $next_digit)))
    (local.get $n))

  ;; Adds to the count, which stays within 9 digits.
  (func $add (param $n i32)
    (global.set $count (i32.add (global.get $count) (local.get $n)))
    (if (i32.gt_u (global.get $count) (i32.const 999999999))
      (then (global.set $count (i32.const 999999999)))))

  ;; Puts a text at the end of the answer.
  (func $put (param $from i32) (param $len i32)
    (memory.copy (global.get $to) (local.get $from) (local.get $len))
    (global.set $to (i32.add (global.get $to) (local.get $len))))

  ;; Puts the count there, in digits.
  (func $put_count
    (local $rest i32) (local $digits i32)
    (local.set $rest (global.get $count))
    (loop $size
      (local.set $digits (i32.add (local.get $digits) (i32.const 1)))
      (local.set $rest (i32.div_u (local.get $rest) (i32.const 10)))
      (br_if $size (local.get $rest)))
    (local.set $rest (global.get $count))
    (global.set $to (i32.add (global.get $to) (local.get $digits)))
    (loop $digit
      (i32.store8
        (i32.sub (global.get $to) (i32.const 1))
        (i32.add (i32.rem_u (local.get $rest) (i32.const 10)) (i32.const 48)))
      (global.set $to (i32.sub (global.get $to) (i32.const 1)))
      (local.set $rest (i32.div_u (local.get $rest) (i32.const 10)))
      (br_if $digit (local.get $rest)))
    (global.set $to (i32.add (global.get $to) (local.get $digits))))

  ;; "connected", the count for its widget, and the count to be saved.
  (func $say (result i64)
    (global.set $to (global.get $answer))
    (call $put (i32.const 256) (i32.const 84))
    (call $put_count)
    (call $put (i32.const 384) (i32.const 45))
    (call $put_count)
    (call $put (i32.const 448) (i32.const 3))
    (call $pack (global.get $answer) (i32.sub (global.get $to) (global.get $answer))))

  ;; An answer as the host reads it: the place in the upper half, the length in the lower.
  (func $pack (param $at i32) (param $len i32) (result i64)
    (i64.or
      (i64.shl (i64.extend_i32_u (local.get $at)) (i64.const 32))
      (i64.extend_i32_u (local.get $len))))

  ;; One event. 0 is an answer without an action.
  (func (export "so_event")
    (param $head i32) (param $head_len i32) (param $body i32) (param $body_len i32) (result i64)
    (local $end i32) (local $at i32)
    (local.set $end (i32.add (local.get $head) (local.get $head_len)))

    ;; The first one is always "start".
    (if (i32.eqz (global.get $started))
      (then
        (global.set $started (i32.const 1))
        (global.set $sharing
          (call $after (local.get $head) (local.get $end) (i32.const 16) (i32.const 14)))
        (if (i32.eqz (global.get $sharing))
          (then (return (call $pack (i32.const 112) (i32.const 30)))))
        ;; "Start at zero" is on: what was saved is not asked for.
        (if (call $after (local.get $head) (local.get $end) (i32.const 224) (i32.const 16))
          (then (return (call $say))))
        (return (call $pack (i32.const 144) (i32.const 74)))))
    (if (i32.eqz (global.get $sharing)) (then (return (i64.const 0))))

    ;; Things happened in the game: one "kind" for each.
    (if (call $after (local.get $head) (local.get $end) (i32.const 32) (i32.const 16))
      (then
        (local.set $at (local.get $head))
        (block $counted
          (loop $item
            (local.set $at
              (call $after (local.get $at) (local.get $end) (i32.const 80) (i32.const 8)))
            (br_if $counted (i32.eqz (local.get $at)))
            (call $add (i32.const 1))
            (br $item)))
        (return (call $say))))

    ;; A link. StarOrg Codex has checked it: the count is there, and it is 1 to 99.
    (if (call $after (local.get $head) (local.get $end) (i32.const 464) (i32.const 10))
      (then
        (local.set $at
          (call $after (local.get $head) (local.get $end) (i32.const 480) (i32.const 8)))
        (if (local.get $at)
          (then
            (call $add (call $number (local.get $at)))
            (return (call $say))))))

    ;; The number of the last time. There is none at the very first start.
    (if (call $after (local.get $head) (local.get $end) (i32.const 48) (i32.const 17))
      (then
        (local.set $at
          (call $after (local.get $head) (local.get $end) (i32.const 96) (i32.const 9)))
        (if (local.get $at)
          (then
            (call $add (call $number (local.get $at)))
            (return (call $say))))))
    (i64.const 0)))
