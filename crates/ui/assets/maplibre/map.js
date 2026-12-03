// The map of the Search Tool (docs/architecture/ui.md): MapLibre GL 6.10 with the public OpenFreeMap basemap
// (OpenStreetMap data, no key). The style follows the theme of the page.
import * as maplibregl from './maplibre-gl.mjs';

const style = () =>
  `https://tiles.openfreemap.org/styles/${document.documentElement.getAttribute('data-theme') === 'dark' ? 'dark' : 'positron'}`;
const empty = { type: 'FeatureCollection', features: [] };
const dot = (color, radius) => ({ 'circle-radius': radius, 'circle-color': color, 'circle-stroke-color': '#ffffff', 'circle-stroke-width': 2 });

// Mounts the map in the element `id`. A click on the map gives its point to `onPick(lat, lon)`.
export function mount(id, lat, lon, onPick) {
  const map = new maplibregl.Map({ container: id, center: [lon, lat], zoom: 15, style: style(), attributionControl: { compact: true } });
  map.last = { features: empty, point: empty };
  // A new style deletes the layers of the Features: add them again after each style.
  map.on('style.load', () => {
    map.addSource('features', { type: 'geojson', data: map.last.features });
    map.addSource('point', { type: 'geojson', data: map.last.point });
    map.addLayer({ id: 'features', type: 'circle', source: 'features', paint: dot('#0e7c9c', 6) });
    map.addLayer({ id: 'point', type: 'circle', source: 'point', paint: dot('#e5482d', 7) });
  });
  map.addControl(new maplibregl.NavigationControl({ showCompass: false }));
  map.on('click', (e) => onPick(e.lngLat.lat, e.lngLat.lng));
  const popup = new maplibregl.Popup({ closeButton: false, closeOnClick: false });
  map.on('mousemove', 'features', (e) => {
    map.getCanvas().style.cursor = 'pointer';
    popup.setLngLat(e.features[0].geometry.coordinates).setText(e.features[0].properties.label || '').addTo(map);
  });
  map.on('mouseleave', 'features', () => {
    map.getCanvas().style.cursor = '';
    popup.remove();
  });
  new MutationObserver(() => map.setStyle(style())).observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['data-theme'],
  });
  return map;
}

// Shows the Features of a Pelias response and the asked point (`lat` null: no point), then fits the view.
export function show(map, body, lat, lon) {
  const features = (body && body.features) || [];
  map.last = {
    features: { type: 'FeatureCollection', features },
    point: lat === null ? empty : { type: 'Feature', geometry: { type: 'Point', coordinates: [lon, lat] }, properties: {} },
  };
  if (map.getSource('features')) {
    map.getSource('features').setData(map.last.features);
    map.getSource('point').setData(map.last.point);
  }
  const coords = features.map((f) => f.geometry.coordinates);
  if (lat !== null) coords.push([lon, lat]);
  if (coords.length === 1) map.easeTo({ center: coords[0], zoom: Math.max(map.getZoom(), 15) });
  if (coords.length > 1) {
    const b = coords.reduce((b, c) => b.extend(c), new maplibregl.LngLatBounds(coords[0], coords[0]));
    map.fitBounds(b, { padding: 48, maxZoom: 18 });
  }
}
