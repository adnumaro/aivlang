// An optional Three.js presenter. The shared layers remain available on
// native surfaces, in the unenhanced build and if WebGL2 is unavailable.
import {WebGLRenderer,Scene,AmbientLight,DirectionalLight,OrthographicCamera,Group,
  CylinderGeometry,MeshStandardMaterial,Mesh} from 'three'

export default function discs(root, slot) {
  const canvas = document.createElement('canvas')
  canvas.setAttribute('aria-hidden','true')
  const scene = new Scene()
  const key = new DirectionalLight(0xfffaf3,2.4)
  key.position.set(-4,6,9)
  scene.add(key,new AmbientLight(0xfffaff,1.25))
  const group = new Group()
  const geometry = new CylinderGeometry(1,1,1,100)
  scene.add(group)
  let renderer, camera, bounds, visible = []
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)')
  function fallback() {
    canvas.remove()
    for (const element of visible) element.removeAttribute('data-suppressed')
    visible = []
    bounds = null
  }
  canvas.addEventListener('webglcontextlost',fallback)
  function show(x=0,y=0) {
    group.rotation.set(-.55 + y*.55, -.36 + x*.64, 0)
    renderer.render(scene,camera)
  }
  root.addEventListener('pointermove', e => {
    if (!bounds || reduced.matches || e.pointerType !== 'mouse') return
    const box = canvas.getBoundingClientRect()
    const clamp = f => Math.max(-.5,Math.min(.5,f))
    show(clamp((e.clientX-box.x)/box.width-.5),clamp((e.clientY-box.y)/box.height-.5))
  })
  root.addEventListener('pointerleave', () => { if (bounds) show() })
  return (rows,nodes) => {
    const target = rows.find(row => row.rule.token === slot.target)
    const parts = rows.filter(row => row.rule.token.startsWith(slot.parts) && row.rule.fill >= 0)
    fallback()
    for (const mesh of group.children) mesh.material.dispose()
    group.clear()
    if (!target || !parts.length) return
    try {
      if (!renderer) {
        const context = canvas.getContext('webgl2',{alpha:true,antialias:true})
        if (!context) return
        renderer = new WebGLRenderer({canvas,context,alpha:true,antialias:true})
        renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1,2))
      }
      if (renderer.getContext().isContextLost()) return
      const {x,y,w,h} = target.rect
      const depth = Math.min(w,h) * .51 / parts.length
      camera = new OrthographicCamera(-w*.59,w*.59,h*.59,-h*.59,.1,5000)
      camera.position.z = 2000
      renderer.setSize(w,h)
      for (const [i,{rule,rect:r}] of parts.entries()) {
        const mesh = new Mesh(geometry,new MeshStandardMaterial({color:rule.fill,roughness:.62}))
        mesh.scale.set(r.w/2,depth*.92,r.h/2)
        mesh.rotation.x = Math.PI/2
        mesh.position.set(r.x-x+(r.w-w)/2,y-r.y+(h-r.h)/2,(i-(parts.length-1)/2)*depth)
        group.add(mesh)
      }
      show()
      nodes.get(target.id).append(canvas)
      visible = parts.map(row => nodes.get(row.id))
      for (const element of visible) element.setAttribute('data-suppressed','')
      bounds = target.rect
    } catch (error) {
      fallback()
      console.warn('Using portable Aiv layers.',error)
    }
  }
}
