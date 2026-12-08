-- The file a buffer came from: its path, its stamp when it was last read or written (false for a
-- file that isn't there yet), and the buffer's version then. With these the four states of the
-- book's Files chapter fall out: modified is the version moving, and a change on disk is the stamp.
-- Opening, saving and reloading never copy the text into Lua.
local File = {}

File.__index = File

-- A file that isn't there opens empty, or with `opts.empty`, and saving it expects it still
-- isn't.
function File.open(path, opts)
    local buf, stamp = coroutine.yield({ 'read', path, buffer = true })
    if not buf then
        if stamp ~= 'missing' then return nil, stamp end
        buf, stamp = gauchito.buf.new(opts and opts.empty), false
    end
    return setmetatable({ path = path, buf = buf, stamp = stamp, saved = buf.version }, File)
end

-- A buffer with no file yet; it gets one on its first save with a path.
function File.new(buf) return setmetatable({ buf = buf, stamp = false, saved = buf.version }, File) end

function File:modified() return self.buf.version ~= self.saved end

-- Writes the buffer to its path, or to `opts.path`, which becomes its path. It is refused with
-- `changed on disk` when someone else wrote the file since, unless `opts.force`, which also
-- makes the missing folders.
function File:save(opts)
    opts = opts or {}
    local path = opts.path or self.path
    if not path then return nil, 'no path' end
    local version = self.buf.version
    local request = { 'write', path, self.buf, force = opts.force, parents = opts.force }
    if not opts.force then request.expected = path == self.path and self.stamp or false end
    local stamp, err = coroutine.yield(request)
    if not stamp then return nil, err end
    self.path, self.stamp, self.saved = path, stamp, version
    return true
end

-- Takes in what is on disk through the edits that differ, so positions on text that didn't
-- change stay on it.
function File:reload()
    local new, stamp = coroutine.yield({ 'read', self.path, buffer = true })
    if not new then return nil, stamp end
    self.buf:replace(new)
    self.stamp, self.saved = stamp, self.buf.version
    return true
end

return File
