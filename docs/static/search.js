const box = document.querySelector('.search')
const input = box.querySelector('input')
const list = box.querySelector('.results')
const index = elasticlunr.Index.load(window.searchIndex)
let reference = []

fetch(box.dataset.reference)
    .then((response) => response.json())
    .then((sections) => {
        for (const [slug, section] of Object.entries(sections)) {
            for (const item of section.items.filter((item) => item.kind !== 'group')) {
                reference.push({ title: item.name, where: `Reference, ${slug}`, url: `${box.dataset.base}/reference/${slug}/#${item.id}` })
            }
        }
    })

function found(query) {
    const calls = reference.filter((entry) => entry.title.toLowerCase().includes(query.toLowerCase()))
    const pages = index.search(query, { bool: 'AND', expand: true }).map((hit) => ({ title: hit.doc.title, where: 'Page', url: hit.ref }))

    return calls.concat(pages).slice(0, 12)
}

function show(entries) {
    list.replaceChildren()

    for (const entry of entries) {
        const link = document.createElement('a')
        const where = document.createElement('small')

        link.href = entry.url
        link.textContent = entry.title
        where.textContent = entry.where
        link.append(where)
        list.append(document.createElement('li'))
        list.lastChild.append(link)
    }

    list.hidden = entries.length === 0
}

input.addEventListener('input', () => show(input.value.trim() ? found(input.value.trim()) : []))

document.addEventListener('keydown', (event) => {
    const shortcut = (event.metaKey || event.ctrlKey) && event.key === 'k'
    const slash = event.key === '/' && document.activeElement !== input

    if (shortcut || slash) {
        event.preventDefault()
        input.focus()
        input.select()
    }

    if (event.key === 'Escape') {
        show([])
        input.blur()
    }
})

document.addEventListener('click', (event) => {
    if (!box.contains(event.target)) show([])
})
