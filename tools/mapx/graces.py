from regulation import binder, rows
def graces():
    f = binder()
    conv = [r for _, r in rows(f, 'WorldMapLegacyConvParam', 'WORLD_MAP_LEGACY_CONV_PARAM_ST')]
    def glob(area, gx, gz, p, depth=0):
        if area in (60, 61):
            return area, gx * 256 + p[0], gz * 256 + p[2]
        if depth > 4: return None
        for c in conv:
            if (c['src_area_no'], c['src_grid_x_no'], c['src_grid_z_no']) == (area, gx, gz):
                q = [c['dst_pos_x'] + p[0] - c['src_pos_x'], 0, c['dst_pos_z'] + p[2] - c['src_pos_z']]
                return glob(c['dst_area_no'], c['dst_grid_x_no'], c['dst_grid_z_no'], q, depth + 1)
    out = []
    for rid, r in rows(f, 'BonfireWarpParam', 'BONFIRE_WARP_PARAM_ST'):
        if not r['eventflag_id']: continue
        g = glob(r['area_no'], r['grid_x_no'], r['grid_z_no'], [r['pos_x'], 0, r['pos_z']])
        if g: out.append((rid, r['area_no']) + g)
    return out
