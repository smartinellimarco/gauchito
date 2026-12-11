Output docs/static/demos/tutorial-typing.gif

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
Down Sleep 300ms Down Sleep 300ms
Right@40ms 18 Sleep 500ms
Type " today" Sleep 600ms
Enter Sleep 300ms
Type "- buy yerba" Sleep 800ms
Backspace@150ms 5 Sleep 400ms
Type "mate" Sleep 1500ms

Hide
Ctrl+Q
Ctrl+Q
