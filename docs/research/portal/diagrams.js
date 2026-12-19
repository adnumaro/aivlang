;(function () {
  const panel = document.getElementById('diagram2');
  if (!panel) return;
  const details = {
    both: ['Excluded path', 'The entry point can request publication. Its policy forbids direct calls from main to aiv/store.'],
    grants: ['Direct permissions', 'Only narrative/publish can read from and write to the store. main can print and narrative/chapter uses no effectful primitives.'],
    effects: ['Possible effects', 'main.main declares Print, Read and Write because it calls narrative/publish.run. That contract gives the entry point no direct access to the store.']
  };
  const buttons = panel.querySelectorAll('button[data-view]');
  const note = document.getElementById('aivmap-detail');
  buttons.forEach(button => button.addEventListener('click', () => {
    const view = button.dataset.view;
    panel.dataset.view = view;
    buttons.forEach(b => b.setAttribute('aria-pressed', String(b === button)));
    const lead = document.createElement('b');
    lead.textContent = details[view][0];
    note.replaceChildren(lead, document.createTextNode(' ' + details[view][1]));
  }));
})();
