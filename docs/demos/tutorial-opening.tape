Output docs/static/demos/tutorial-opening.gif

Set Shell zsh
Set FontSize 18
Set Width 900
Set Height 300
Set Padding 16
Set TypingSpeed 90ms
Set Theme "Catppuccin Latte"

Hide
Type "rm -rf /tmp/gauchito-demo && mkdir -p /tmp/gauchito-demo/config/gauchito" Enter
Type "awk '/^## Opening the file/{s=1;next} /^## /{s=0} s && /^```lua/{f=1;next} /^```/{f=0} s && f' docs/content/tutorial.md > /tmp/gauchito-demo/config/gauchito/init.lua" Enter
Type "printf 'Things to do\\n\\n- water the plants\\n- call the bank\\n' > /tmp/gauchito-demo/notes.txt" Enter
Type "export XDG_CONFIG_HOME=/tmp/gauchito-demo/config PROMPT='$ ' && cd /tmp/gauchito-demo && clear" Enter
Show

Sleep 500ms
Type "gau notes.txt" Sleep 400ms Enter
Sleep 1500ms
Type "gau new.txt" Sleep 400ms Enter
Sleep 2500ms
