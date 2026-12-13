" backdrop.vim: settings and the timer for the Starlight backdrop patch (backdrop.c).
" Put it in your vimrc, or :source it. Needs a Vim built with the patch.
"
"   :Backdrop            toggle the sky on/off
"   :Backdrop 1-7        show Starlight 1..7
"   :Backdrop off

set termguicolors
let g:backdrop = get(g:, 'backdrop', 'on')
let g:backdrop_sky = get(g:, 'backdrop_sky', 1)
let g:backdrop_sky_dir = get(g:, 'backdrop_sky_dir', expand('<sfile>:p:h') .. '/../../../shared/skies')
let g:backdrop_intensity = get(g:, 'backdrop_intensity', 10)
let g:backdrop_speed = get(g:, 'backdrop_speed', 3)

" The patch draws whenever Vim updates the screen; this makes that happen
" 24 times a second. :redraw only redraws what changed, so it is cheap.
function! s:Tick(timer) abort
  if g:backdrop ==# 'off'
    return
  endif
  " Not while typing a command or in a prompt: :redraw would clear it.
  if mode() =~# '^[c!r]'
    return
  endif
  redraw
endfunction

if !exists('s:timer')
  let s:timer = timer_start(1000 / 24, function('s:Tick'), {'repeat': -1})
endif

function! s:Backdrop(...) abort
  if a:0 == 0
    let g:backdrop = g:backdrop ==# 'off' ? 'on' : 'off'
  elseif a:1 =~# '^[1-7]$'
    let g:backdrop = 'on'
    let g:backdrop_sky = str2nr(a:1)
  else
    let g:backdrop = a:1
  endif
  redraw!
endfunction
command! -nargs=* Backdrop call s:Backdrop(<f-args>)
