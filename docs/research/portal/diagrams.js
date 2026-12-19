;(function () {
  const panel = document.getElementById('diagram2');
  if (!panel) return;
  const details = {
    both: ['Separate roles', 'The entry point chooses chapter 42. The service can commit the supplied request but cannot issue a replacement for chapter 43.'],
    grants: ['Direct permissions', 'Only aiv/once/chapters holds the read and write grants. The manifest limits which operations each caller can use.'],
    effects: ['Possible effects', 'Both calls to publish.run allow a write. The first records the publication. The retry retrieves the original receipt without writing again.']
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
