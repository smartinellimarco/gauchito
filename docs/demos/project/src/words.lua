local words = {}

function words.count(text)
    local total = 0
    for _ in text:gmatch('%S+') do
        total = total + 1
    end
    return total
end

function words.longest(text)
    local longest = ''
    for word in text:gmatch('%S+') do
        if #word > #longest then longest = word end
    end
    return longest
end

return words
