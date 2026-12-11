local words = require('words')

local text = io.read('a')
print(words.count(text), words.longest(text))
