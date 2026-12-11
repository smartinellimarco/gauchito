Output docs/static/demos/tutorial-quitting.gif

Set Shell zsh
Set FontSize 18
Set Width 900
Set Height 300
Set Padding 16
Set TypingSpeed 90ms
Set Theme "Catppuccin Latte"

Hide
Type "rm -rf /tmp/gauchito-demo && mkdir /tmp/gauchito-demo" Enter
Type "awk '/## The whole file/{w=1} w && /^```lua/{f=1;next} /^```/{f=0} f' docs/content/tutorial.md > /tmp/gauchito-demo/init.lua" Enter
Type "printf 'Things to do\n\n- water the plants\n- call the bank\n' > /tmp/gauchito-demo/notes.txt" Enter
Type "cd /tmp/gauchito-demo && clear" Enter
Type "gau -c init.lua notes.txt" Enter
Sleep 1s
Show

Sleep 800ms
Right@40ms 12 Sleep 300ms
Type "?" Sleep 1s
Ctrl+Q Sleep 2500ms

Hide
Ctrl+Q
Ctrl+Q
