function csrfToken() {
    return document.querySelector('meta[name="csrf-token"]')?.getAttribute('content') || '';
}

function escapeHtml(value) {
    return String(value ?? '')
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;');
}

// Workspace inline rename
document.querySelectorAll('[data-workspace-rename]').forEach((root) => {
    const viewBlock = root.querySelector('[data-rename-view]');
    const editBlock = root.querySelector('[data-rename-edit]');
    const display = root.querySelector('[data-rename-display]');
    const input = root.querySelector('[data-rename-input]');
    const originalName = root.dataset.originalName;

    root.querySelector('[data-rename-start]')?.addEventListener('click', () => {
        viewBlock.classList.add('hidden');
        editBlock.classList.remove('hidden');
        input.value = display.textContent.trim();
        input.focus();
        input.select();
    });

    root.querySelector('[data-rename-cancel]')?.addEventListener('click', () => {
        input.value = originalName;
        editBlock.classList.add('hidden');
        viewBlock.classList.remove('hidden');
    });

    input?.addEventListener('keydown', (event) => {
        if (event.key === 'Escape') {
            root.querySelector('[data-rename-cancel]')?.click();
        }
    });
});

// Workspace job context switcher
document.querySelectorAll('[data-practice-job-context]').forEach((root) => {
    const select = root.querySelector('select[name="job_listing_id"]');
    const textarea = root.querySelector('#practice_job_description');
    if (!select || !textarea) return;

    const syncDescription = () => {
        const option = select.selectedOptions[0];
        if (option && option.value) {
            textarea.value = option.dataset.description || '';
            textarea.readOnly = true;
            textarea.classList.add('bg-base-200/70');
        } else {
            textarea.readOnly = false;
            textarea.classList.remove('bg-base-200/70');
        }
    };

    select.addEventListener('change', syncDescription);
    syncDescription();
});

// Evaluation polling when processing
document.querySelectorAll('[data-eval-poll-url]').forEach((el) => {
    const pollUrl = el.dataset.evalPollUrl;
    if (!pollUrl) return;

    const timer = window.setInterval(async () => {
        try {
            const resp = await fetch(pollUrl, { headers: { Accept: 'application/json' } });
            if (!resp.ok) return;
            const data = await resp.json();
            if (data.status && data.status !== 'processing') {
                window.clearInterval(timer);
                window.location.href = data.reloadUrl || window.location.href;
            }
        } catch {
            // keep polling
        }
    }, 2000);
});

// User picker widget (search + CSV import + selected chips)
document.querySelectorAll('[data-user-picker]').forEach((root) => {
    const searchUrl = root.dataset.searchUrl;
    const csvUrl = root.dataset.csvUrl;
    const fieldName = root.dataset.fieldName || '';
    const moduleId = root.dataset.moduleId || '';
    const searchInput = root.querySelector('[data-picker-search]');
    const resultsBox = root.querySelector('[data-picker-results]');
    const selectedBox = root.querySelector('[data-picker-selected]');
    const hiddenInputsBox = root.querySelector('[data-picker-hidden-inputs]');
    const csvTextarea = root.querySelector('[data-picker-csv-text]');
    const csvFile = root.querySelector('[data-picker-csv-file]');
    const csvImportBtn = root.querySelector('[data-picker-csv-import]');
    const errorBox = root.querySelector('[data-picker-error]');

    const selected = new Map();

    // Hydrate pre-selected chips if rendered server-side
    root.querySelectorAll('[data-preselected-user]').forEach((node) => {
        const user = {
            id: Number(node.dataset.userId),
            first_name: node.dataset.firstName,
            last_name: node.dataset.lastName,
            email: node.dataset.email,
            picker_note: node.dataset.pickerNote || null,
        };
        selected.set(user.id, user);
    });

    const renderSelected = () => {
        selectedBox.innerHTML = '';
        if (hiddenInputsBox) hiddenInputsBox.innerHTML = '';

        selected.forEach((user) => {
            const chip = document.createElement('span');
            chip.className = 'badge badge-neutral gap-2 py-3';
            chip.innerHTML = `<span>${escapeHtml(user.first_name)} ${escapeHtml(user.last_name)} (${escapeHtml(user.email)})</span>
                <button type="button" class="btn btn-ghost btn-xs px-1" aria-label="Remove">&times;</button>`;
            chip.querySelector('button').addEventListener('click', () => {
                selected.delete(user.id);
                renderSelected();
            });
            selectedBox.appendChild(chip);

            if (hiddenInputsBox && fieldName) {
                const input = document.createElement('input');
                input.type = 'hidden';
                input.name = fieldName === 'emails' ? 'emails[]' : `${fieldName}[]`;
                input.value = fieldName === 'emails' ? user.email : String(user.id);
                hiddenInputsBox.appendChild(input);
            }
        });
    };

    renderSelected();

    let debounceTimer = null;
    searchInput?.addEventListener('input', () => {
        window.clearTimeout(debounceTimer);
        const q = searchInput.value.trim();
        if (!q) {
            resultsBox.innerHTML = '';
            return;
        }
        debounceTimer = window.setTimeout(async () => {
            const params = new URLSearchParams({ q });
            selected.forEach((u) => params.append('exclude[]', String(u.id)));
            const resp = await fetch(`${searchUrl}?${params.toString()}`, {
                headers: { Accept: 'application/json' },
            });
            if (!resp.ok) return;
            const data = await resp.json();
            resultsBox.innerHTML = '';
            (data.users || []).forEach((user) => {
                const btn = document.createElement('button');
                btn.type = 'button';
                btn.className =
                    'flex w-full items-center justify-between rounded-btn px-3 py-2 text-left text-sm hover:bg-base-200';
                btn.innerHTML = `<span><span class="font-medium">${escapeHtml(user.first_name)} ${escapeHtml(user.last_name)}</span> <span class="text-base-content/60">${escapeHtml(user.email)}</span></span>${user.picker_note ? `<span class="badge badge-ghost badge-xs">${escapeHtml(user.picker_note)}</span>` : ''}`;
                btn.addEventListener('click', () => {
                    selected.set(user.id, user);
                    searchInput.value = '';
                    resultsBox.innerHTML = '';
                    renderSelected();
                });
                resultsBox.appendChild(btn);
            });
        }, 180);
    });

    csvImportBtn?.addEventListener('click', async () => {
        if (!csvUrl) return;
        if (errorBox) {
            errorBox.textContent = '';
            errorBox.classList.add('hidden');
        }

        const formData = new FormData();
        if (moduleId) formData.append('module_id', moduleId);
        if (csvFile?.files?.[0]) {
            formData.append('emails_csv_file', csvFile.files[0]);
        } else if (csvTextarea?.value) {
            formData.append('csv_string', csvTextarea.value);
        }

        const resp = await fetch(csvUrl, {
            method: 'POST',
            headers: {
                Accept: 'application/json',
                'X-CSRF-TOKEN': csrfToken(),
            },
            body: formData,
        });

        const payload = await resp.json().catch(() => ({}));
        if (!resp.ok) {
            const firstErr = Object.values(payload.errors || {})[0]?.[0] || payload.message || 'Could not import list.';
            if (errorBox) {
                errorBox.textContent = firstErr;
                errorBox.classList.remove('hidden');
            }
            return;
        }

        (payload.users || []).forEach((user) => selected.set(user.id, user));
        if (csvTextarea) csvTextarea.value = '';
        if (csvFile) csvFile.value = '';
        renderSelected();
    });
});

// Client-side member table filter
document.querySelectorAll('[data-member-filter]').forEach((input) => {
    const tableId = input.dataset.memberFilter;
    const scope = tableId ? document.getElementById(tableId) : input.closest('section');
    if (!scope) return;

    const filterRows = () => {
        const needle = input.value.trim().toLowerCase();
        scope.querySelectorAll('tr[data-member-search]').forEach((row) => {
            const haystack = row.dataset.memberSearch || '';
            row.classList.toggle('hidden', needle !== '' && !haystack.includes(needle));
        });
    };

    input.addEventListener('input', filterRows);
    filterRows();
});
