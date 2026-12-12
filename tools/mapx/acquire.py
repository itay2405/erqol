"""Where to get every item: world pickups, boss and NPC rewards, Enia's remembrance trades, merchants
and enemy drops, from the game's item lots and shops plus Paramdex's community row names
(data/paramdex). Writes data/acquire.tsv: name, stage (0-5, see builds.toml), waypoint spec, text.
    python acquire.py
"""
import os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from graces import graces

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
PD = os.path.join(ROOT, 'data', 'paramdex')

# Region -> stage of the game (matches the stages in data/builds.toml).
STAGE = {
    'Stranded Graveyard': 0, 'Limgrave': 0, 'Stormhill': 0, 'Weeping Peninsula': 0, 'Stormveil Castle': 0, 'Roundtable Hold': 0,
    'Liurnia of the Lakes': 1, 'Academy of Raya Lucaria': 1, 'Moonlight Altar': 1, 'Caelid': 1, 'Swamp of Aeonia': 1,
    "Greyoll's Dragonbarrow": 1, 'Siofra River': 1, 'Ainsel River': 1, 'Ainsel River Main': 1, 'Lake of Rot': 2,
    'Altus Plateau': 2, 'Capital Outskirts': 2, 'Mt. Gelmir': 2, 'Volcano Manor': 2, 'Nokron, Eternal City': 2,
    'Leyndell, Royal Capital': 3, 'Nokron / Siofra': 2, 'Ainsel/Lake of Rot': 2, 'Raya Lucaria': 1, 'Volcano Manor': 2, 'Subterranean Shunning,Grounds': 3, 'Deeproot Depths': 3, 'Mountaintops of the Giants': 3,
    'Forbidden Lands': 3, 'Flame Peak': 3, 'Consecrated Snowfield': 4, 'Mohgwyn Palace': 4, 'Crumbling Farum Azula': 4,
    'Leyndell, Ashen Capital': 4, "Miquella's Haligtree": 4, 'Elphael, Brace of the Haligtree': 4, 'Stone Platform': 4,
}
DLC_STAGE = 5

# Where the main merchants stand (grace for the waypoint, stage).
MERCHANT = {
    'Twin Maiden Husks': ('Table of Lost Grace', 0), 'Enia': ('Table of Lost Grace', 0), 'Merchant Kalé': ('Church of Elleh', 0),
    'Kale': ('Church of Elleh', 0), 'Sorceress Sellen': ('Waypoint Ruins Cellar', 0), 'Sellen': ('Waypoint Ruins Cellar', 0),
    'Brother Corhyn': ('Table of Lost Grace', 0), 'Gowry': ("Gowry's Shack", 1), 'Thops': ('Church of Irith', 1),
    'Preceptor Seluvis': ("Seluvis's Rise", 1), 'Seluvis': ("Seluvis's Rise", 1), 'Miriel': ('Church of Vows', 1),
    'Miriel, Pastor of Vows': ('Church of Vows', 1), 'Pidia': ('Caria Manor', 1), 'Iji': ('Kingsrealm Ruins', 1),
}

# Items whose row names don't say enough (NPC invaders, quest rewards).
OVERRIDE = {
    'Dragon Halberd': ('', 1, 'Defeat the Dragonkin Soldier at Siofra River (underground, below Limgrave).'),
    "Ordovis's Greatsword": ("grace:Auriza Hero's Grave", 2, "Defeat Crucible Knight Ordovis at the end of Auriza Hero's Grave (Capital Outskirts)."),
    "Loretta's War Sickle": ('', 4, "Defeat Loretta, Knight of the Haligtree, at the Haligtree Promenade (Miquella's Haligtree)."),
    "Marais Executioner's Sword": ('', 2, 'Defeat Elemer of the Briar in the Shaded Castle (Altus Plateau).'),
    "Black Flame's Protection": ('grace:Table of Lost Grace', 2, 'Sold by Brother Corhyn (Roundtable Hold) after you give him the Godskin Prayerbook.'),
    "Gargoyle's Blackblade": ('', 1, 'Defeat the Black Blade Kindred outside the Bestial Sanctum (Caelid, Dragonbarrow).'),
    'Ruins Greatsword': ('', 1, 'Defeat the Misbegotten Warrior and Crucible Knight duo in Redmane Castle (Caelid; before or after the festival).'),
    "Loretta's Greatbow": ('', 1, 'Defeat Royal Knight Loretta at Caria Manor (Liurnia).'),
    "Flock's Canvas Talisman": ('', 1, "Gowry (Gowry's Shack, Caelid): on his body when his quest ends, or if you kill him."),
    "Magma Wyrm's Scalesword": ('boss:39200800', 1, 'Defeat Magma Wyrm Makar at the end of the Ruin-Strewn Precipice (Liurnia).'),
    'Grave Scythe': ('', 0, 'Random drop from skeletons that carry it (catacombs in Limgrave and Liurnia).'),
    "Serpent-God's Curved Sword": ('', 1, 'Ruin-Strewn Precipice (Liurnia), on the way down to Magma Wyrm Makar.'),
    'Dragon Communion Seal': ('grace:Stranded Graveyard', 0, "Fringefolk Hero's Grave (next to the very first grace): open the double Imp Seal with two Stonesword Keys, go down the chariot tunnel, take the upper branch to its end and kill the Banished Knight in the small room."),
    "Agheel's Flame": ('grace:Church of Dragon Communion', 0, 'Buy it with a Dragon Heart at the Church of Dragon Communion: the islet reached through Coastal Cave (Limgrave). Dragon Hearts drop from the dragons in the open world. Unlocked by killing Flying Dragon Agheel (Agheel Lake).'),
    'Dragonclaw': ('grace:Church of Dragon Communion', 0, 'Buy it with a Dragon Heart at the Church of Dragon Communion: the islet reached through Coastal Cave (Limgrave). Dragon Hearts drop from the dragons in the open world.'),
    'Dragonmaw': ('', 1, 'Buy it with Dragon Hearts at the Cathedral of Dragon Communion (Caelid, south coast).'),
    'Rotten Breath': ('', 1, 'Buy it with Dragon Hearts at a Dragon Communion altar after killing Ekzykes (Caelid, by the Caelid Highway).'),
    'Butchering Knife': ('', 2, 'Dropped by the invader Anastasia, Tarnished-Eater (she can also be summoned against you at Volcano Manor).'),
    'Collapsing Stars': ('', 1, "Chest in War-Dead Catacombs, opened at the north edge of Radahn's arena after you beat him: drop to the scarlet-rot floor, chest by the west wall."),
    "Golem's Halberd": ('grace:Limgrave Tower Bridge', 1, 'Random drop from Golems that carry it; the earliest respawning one stands by the Limgrave Tower Bridge (Liurnia).'),
    'Gravel Stone Seal': ('grace:West Capital Rampart', 3, 'Leyndell: from West Capital Rampart go north, jump the balcony railing beside the Fortified Manor; the spear Leyndell Knight drops it. Lost once the capital turns to ash.'),
    'Magic Scorpion Charm': ('', 1, "Preceptor Seluvis's quest: give him the Amber Starlight after he tells you his scheme (lost if Seluvis dies)."),
    "Bandit's Curved Sword": ('grace:Church of Pilgrimage', 0, 'Random drop from skeletal bandits; farm the one next to the Church of Pilgrimage grace (Weeping Peninsula).'),
    'Zweihander': ('', 0, 'Sold by the Isolated Merchant, his shack at the far west of the Weeping Peninsula (3,500 runes).'),
    'Staff of the Guilty': ('', 2, 'Random drop from Thorn Sorcerers with blazing staves: Fort Laiedd (Mt. Gelmir) is the easiest spot.'),
    'Ripple Crescent Halberd': ('grace:Fallen Ruins of the Lake', 1, 'Random drop from Albinaurics in Liurnia: a group of three in the first ruin east of the Fallen Ruins of the Lake grace.'),
    'Crystal Burst': ('', 0, 'Dropped by the Demi-Human Queen in Demi-Human Forest Ruins (Weeping Peninsula).'),
    'Shattering Crystal': ('', 1, 'Raya Lucaria Academy: on a corpse on the west side, second floor, of the Church of the Cuckoo (through the rooftops and the broken window).'),
    'Crystal Staff': ('', 1, 'Academy Crystal Cave (Liurnia): behind an illusory wall in the room before the boss gate.'),
    'Gravity Well': ('', 1, 'Raya Lucaria Academy: an Alabaster Lord that steps out of a gravity portal near the graveyard and the big rotating lift drops it.'),
    "Bloodfiend's Fork": ('', 5, 'Shadow of the Erdtree: random drop from Bloodfiends; at least six at Prospect Town, more near Ruined Forge Lava Intake and Stone Coffin Fissure.'),
    "Dane's Footwork": ('', 5, "Shadow of the Erdtree: on Dryleaf Dane's body after the Leda and allies fight."),
    "Death Knight's Twin Axes": ('', 5, 'Shadow of the Erdtree: defeat the Death Knight in Fog Rift Catacombs.'),
    "Fire Knight's Greatsword": ('grace:Storehouse, First Floor', 5, 'Shadow of the Erdtree: random drop from Fire Knights in Shadow Keep; take the lift southwest from the Storehouse, First Floor grace.'),
    "Horned Warrior's Sword": ('grace:Small Private Altar', 5, 'Shadow of the Erdtree: random drop from Horned Warriors in Belurat; one stands just up the stairs from the Small Private Altar grace.'),
    'Ancient Meteoric Ore Greatsword': ('', 5, 'Shadow of the Erdtree: Ruined Forge Starfall Past: pull the lever, ride the iron door up and jump to the altar on the second level.'),
    'Backhand Blade': ('grace:Scorched Ruins', 5, 'Shadow of the Erdtree: by a coffin northeast of the Scorched Ruins grace (Gravesite Plain).'),
    'Claws of Night': ('', 5, "Shadow of the Erdtree: dropped by the invader Swordhand of Night Anna in the Finger Ruins of Miyr (needs Ymir's questline)."),
    'Dryleaf Arts': ('', 5, 'Shadow of the Erdtree: beat Dryleaf Dane in a duel near Moorth Ruins.'),
    'Star-Lined Sword': ('grace:Cerulean Coast West', 5, 'Shadow of the Erdtree: dropped by Demi-Human Queen Marigga, northeast of the Cerulean Coast West grace.'),
    'Sword Lance': ('grace:Table of Lost Grace', 5, 'Trade the Remembrance of the Wild Boar Rider to Finger Reader Enia (Roundtable Hold).'),
    'Burn, O Flame!': ('grace:Table of Lost Grace', 3, 'Trade the Remembrance of the Fire Giant to Finger Reader Enia (Roundtable Hold).'),
    'Great Katana': ('grace:Abandoned Ailing Village', 5, 'Shadow of the Erdtree: next to the sleeping Ghostflame Dragon on the lake west of the Abandoned Ailing Village grace.'),
    'Black Steel Greathammer': ('', 5, 'Shadow of the Erdtree: guaranteed drop from the Black Knight at the Church of Consolation.'),
    "Devonia's Hammer": ('', 5, 'Shadow of the Erdtree: dropped by Devonia, Crucible Knight, at the Ancient Ruins of Rauh.'),
    'Euporia': ('', 5, 'Shadow of the Erdtree: late (Enir-Ilim): from before the Spiral Rise grace go back down through Belurat, cross the bridge and loot the body by the altar.'),
    "Rakshasa's Great Katana": ('boss:2051440800', 5, 'Shadow of the Erdtree: defeat Rakshasa in the Eastern Nameless Mausoleum, below Bonny Village (Scadu Altus).'),
    "Dragon-Hunter's Great Katana": ('boss:43010800', 5, "Shadow of the Erdtree: defeat the Ancient Dragon-Man at the end of the Dragon's Pit (Gravesite Plain)."),
    "Bloodfiend's Arm": ('', 5, 'Shadow of the Erdtree: random drop from the club-wielding Bloodfiends; farm the ones in Prospect Town.'),
    'Obsidian Lamina': ('', 5, "Shadow of the Erdtree: Sir Ansbach's weapon; you get it when his questline ends (or by defeating him)."),
    'Milady': ('', 5, 'Shadow of the Erdtree: chest at the top of a watchtower in Castle Ensis.'),
    'Sword of Light': ('', 5, 'Shadow of the Erdtree: take the Stone-Sheathed Sword from an altar (Fog Rift Catacombs, Ruins of Unte or Ancient Ruins of Rauh) and convert it at one of the other two.'),
    'Sword of Darkness': ('', 5, 'Shadow of the Erdtree: like the Sword of Light: Stone-Sheathed Sword from one altar, converted at another.'),
    'Spear of the Impaler': ('grace:Table of Lost Grace', 5, 'Trade the Remembrance of the Impaler to Finger Reader Enia (Roundtable Hold).'),
    "Rellana's Twin Blades": ('grace:Table of Lost Grace', 5, 'Trade the Remembrance of the Twin Moon Knight to Finger Reader Enia (Roundtable Hold).'),
    'Staff of the Great Beyond': ('grace:Table of Lost Grace', 5, 'Trade the Remembrance of the Mother of Fingers to Finger Reader Enia (Roundtable Hold).'),
    'Carian Sorcery Sword': ('grace:Highroad Cross', 5, 'Shadow of the Erdtree: chest in Castle Ensis; drop in from the cliff west of the waterfall, west of the Highroad Cross grace.'),
    'Grafted Blade Greatsword': ('boss:1043300800', 0, 'Defeat the Leonine Misbegotten at Castle Morne (Weeping Peninsula).'),
    'Mimic Tear Ashes': ('item:Mimic Tear Ashes', 2, "Nokron, Eternal City: past the Mimic Tear boss area, in the ruins by the Night's Sacred Ground (after Radahn falls)."),
    "Great-Jar's Arsenal": ('', 1, "Beat the Great-Jar's three knights in a row (Caelid, north of the Dragonbarrow)."),
    'Ash of War: Spinning Slash': ("grace:Warmaster's Shack", 0, "Sold by Knight Bernahl at the Warmaster's Shack (Stormhill)."),
    "Prelate's Inferno Crozier": ('', 3, "Random drop from Fire Prelates (big fire monks) at Fort Laiedd and the Fire Giant's Flame Peak."),
    "Clayman's Harpoon": ('', 1, 'Random drop from Claymen (clay sorcerers) in Liurnia, by the Village of the Albinaurics.'),
    "Noble's Slender Sword": ('', 0, 'Random drop from Wandering Nobles (Limgrave and Liurnia).'),
    "Guardian's Swordspear": ('', 2, 'Random drop from Erdtree Guardians (Altus Plateau, Leyndell).'),
    "Rogier's Rapier": ('', 1, "Sorcerer Rogier's quest (Stormveil, then Roundtable Hold); on his body when it ends."),
    'Academy Glintstone Staff': ('', 1, "Thops's quest: give him the Academy Glintstone Key, then find his body in Raya Lucaria (Schoolhouse)."),
    'Ash of War: Flaming Strike': ('', 1, 'A Teardrop Scarab at Redmane Castle (Caelid) drops it.'),
    'Ash of War: Sacred Blade': ('', 0, 'A Teardrop Scarab by the Third Church of Marika (Mistwood, Limgrave) drops it.'),
    'Carian Glintstone Staff': ('item:Carian Glintstone Staff', 1, 'Liurnia: in the Carian Study Hall (Divine Tower of Liurnia approach).'),
    'Clawmark Seal': ('grace:Bestial Sanctum', 1, 'Gurranq at the Bestial Sanctum gives it for your first Deathroot.'),
    'Dark Moon Greatsword': ('', 4, "Ranni's quest: at its end, at Ranni's Rise / Cathedral of Manus Celes."),
    'Estoc': ('grace:Murkwater Cave', 0, 'Sold by Patches (Murkwater Cave, Limgrave) after you spare him.'),
    'Frenzied Flame Seal': ('', 3, "Hyetta's quest: on her body at the Frenzied Flame Proscription (Leyndell sewers)."),
    'Glintstone Kris': ('grace:Waypoint Ruins Cellar', 1, "Sorceress Sellen's quest: rewarded after meeting her in Raya Lucaria."),
    'Howl of Shabriri': ('', 1, 'Frenzied Flame Village (Liurnia, east): in the tower beside the village.'),
    'Ornamental Straight Sword': ('', 1, 'Chapel of Anticipation (reached through the Four Belfries, Liurnia): defeat the Grafted Scion.'),
    'Ripple Blade': ('', 1, 'Sold by Pidia, Carian Servant (Caria Manor, Liurnia).'),
    'Royal Greatsword': ('', 4, "Blaidd's quest: on his body at Ranni's Rise after Ranni's quest advances."),
    'Serpentbone Blade': ('', 2, "Tanith's quest (Volcano Manor): finish all three of her contracts."),
    'Stars of Ruin': ('', 1, "Master Lusat (Sellia Hideaway, Caelid) teaches it once you reach him during Sellen's quest."),
    'Terra Magica': ('item:Terra Magica', 1, 'Raya Lucaria Academy, by the lift down to the Debate Parlor.'),
    'Rivers of Blood': ('grace:Church of Repose', 3, "Bloody Finger Okina invades by the Church of Repose (Mountaintops of the Giants) and drops it."),
    'Nagakiba': ('grace:Murkwater Cave', 1, "Bloody Finger Hunter Yura's quest: finish it (Mt. Gelmir, after Eleonora) or find his body; you can also kill him early (Murkwater Cave area)."),
    'Shard of Alexander': ('', 4, "Iron Fist Alexander's quest: duel him in Crumbling Farum Azula at its end."),
    'Rotten Winged Sword Insignia': ('', 4, "Millicent's quest: side with her against the sisters at Miquella's Haligtree (Prayer Room)."),
    "Millicent's Prosthesis": ('', 4, "Millicent's quest: invade and defeat her at Miquella's Haligtree (Prayer Room)."),
    'Comet Azur': ('grace:Primeval Sorcerer Azur', 2, "Talk to Primeval Sorcerer Azur by the grace of the same name (Mt. Gelmir). Sellen's quest gives it too."),
}

REMEMBRANCE_STAGE = {
    'Grafted': 0, 'Full Moon Queen': 1, 'Starscourge': 1, 'Regal Ancestor': 2, 'Blasphemous': 2, 'Omen King': 3,
    'Naturalborn': 3, 'Lichdragon': 3, 'Fire Giant': 3, 'Black Blade': 4, 'Dragonlord': 4, 'Rot Goddess': 4,
    'Blood Lord': 4, 'Hoarah Loux': 4, 'Elden Beast': 4, 'Elden Remembrance': 4,
}


def names_file(n):
    out = {}
    for l in open(os.path.join(PD, n + '.txt'), encoding='utf-8'):
        k, _, v = l.strip().partition(' ')
        if k.isdigit(): out[int(k)] = v
    return out


def split(v):
    """'[A - B] Item +0 - Skill' -> ('A - B', 'Item')."""
    m = re.match(r'\[([^\]]*)\]\s*(.*)', v)
    br, item = (m.group(1), m.group(2)) if m else ('', v)
    item = re.sub(r'\s\+\d+.*$', '', item).strip()
    item = re.sub(r'\s+x\d+$', '', item).strip()
    return br.strip(), item


def norm(s): return re.sub(r'[^a-z0-9]', '', s.lower())


def main():
    G = names_file('BonfireWarpParam')
    gname = {rid: re.sub(r',(?=\S)', '-', re.sub(r'^\[[^\]]*\]\s*', '', v)) for rid, v in G.items()}
    gregion = {rid: (re.match(r'\[([^\]]*)\]', v) or [None, ''])[1] for rid, v in G.items()}
    gpos = [(rid, w, x, z) for rid, _, w, x, z in graces() if rid in gname]

    def near(world, x, z):
        c = [g for g in gpos if g[1] == world]
        if not c: return None
        return min(c, key=lambda g: (g[2] - x) ** 2 + (g[3] - z) ** 2)[0]

    def stage_of(region, world=60):
        if world == 61: return DLC_STAGE
        if region in STAGE: return STAGE[region]
        k = norm(region)
        if len(k) < 5: return None
        # Short forms ("Stormveil", "Leyndell", "Haligtree", "Farum Azula").
        hit = next((v for n, v in STAGE.items() if k in norm(n) or norm(n) in k), None)
        if hit is not None: return hit
        g = gbyname.get(k)
        return STAGE.get(gregion.get(g, '')) if g else None

    def tile(lot):
        """Approximate global position from a world lot id (10XXYY.... / 20XXYY....)."""
        s = str(lot)
        if len(s) == 10 and s[:2] in ('10', '20'):
            return (60 if s[:2] == '10' else 61), int(s[2:4]) * 256 + 128, int(s[4:6]) * 256 + 128
        return None

    bosses = []  # (normalized name, id, region bracket): names repeat (several Magma Wyrms)
    for rid, v in names_file('GameAreaParam').items():
        b, n = split(v)
        bosses.append((norm(n.replace('-', ' ')), rid, b))
    # Dungeons and landmarks named like a grace ("Raya Lucaria Crystal Tunnel"): that grace and its region.
    gbyname = {norm(n): rid for rid, n in gname.items()}

    def grace_in(parts):
        for p in parts:
            k = norm(p)
            if k in gbyname: return gbyname[k]
            hit = next((rid for n, rid in gbyname.items() if len(n) > 8 and (n.startswith(k) and len(k) > 8)), None)
            if hit: return hit
        return None

    regions = set(gregion.values()) | set(STAGE)

    def place(parts):
        """'Stormhill', 'Deathtouched Catacombs' -> ('Deathtouched Catacombs (Stormhill)', 'Stormhill'); LD = legacy dungeon."""
        if parts and parts[0] == 'LD': parts = parts[1:]
        if not parts: return '', ''
        reg = parts[0]
        return (f"{' - '.join(parts[1:])} ({reg})" if len(parts) > 1 else reg), reg

    def find_boss(parts):
        """Longest boss name inside the bracket's last part; ties go to the boss whose region matches."""
        if not parts: return None
        txt, where = norm(parts[-1].replace('-', ' ')), norm(' '.join(parts[:-1]))
        hits = [(len(k), bool(where) and norm(b).find(where[:8]) >= 0, bid, b) for k, bid, b in bosses if len(k) > 4 and k in txt]
        if not hits: return None
        h = max(hits, key=lambda h: (h[0], h[1]))
        return h[2], h[3]

    NOT_PEOPLE = {'Sorcery', 'Incantation', 'Dragon Communion', 'Field', 'Evergaol'} | regions
    src = {}  # item -> list of (priority, stage, at, text)
    def add(item, pri, stage, at, text):
        if item: src.setdefault(item, []).append((pri, stage if stage is not None else 9, at, text))

    # World pickups with exact positions (item_locs.tsv: name, area, gx, gz, x, y, z, flag).
    for l in open(os.path.join(ROOT, 'data', 'item_locs.tsv'), encoding='utf-8'):
        f = l.rstrip('\n').split('\t')
        if len(f) < 7: continue
        a, gx, gz = int(f[1]), int(f[2]), int(f[3])
        g = None
        if a in (60, 61): g = near(a, gx * 256 + float(f[4]), gz * 256 + float(f[6]))
        reg = gregion.get(g, '') if g else ''
        st = DLC_STAGE if a == 61 or (a >= 20 and a < 30) else stage_of(reg)
        where = f"near {gname[g]} ({reg})" if g else ""
        add(f[0], 1, st, f"item:{f[0]}", f"Lies in the world, {where}." if where else "")

    # Item lots: bosses, NPC rewards, corpses, chests.
    for lot, v in names_file('ItemLotParam_map').items():
        br, item = split(v)
        t = tile(lot)
        g = near(*t) if t else None
        reg = gregion.get(g, '') if g else ''
        parts = [p.strip() for p in br.split(' - ')] if br else []
        boss = find_boss(parts) if parts and parts[0] not in ('Corpse',) else None
        if boss:
            region = boss[1].split(' - ')[0]
            dlc = str(boss[0]).startswith('20') or str(boss[0])[:2] in ('21', '22', '25', '28')
            where, _ = place(parts[:-1])
            add(item, 0, DLC_STAGE if dlc else stage_of(region), f"boss:{boss[0]}", f"Defeat {parts[-1].replace('- ', ', ')} ({where or region}).")
        elif parts and parts[0] == 'Corpse':
            add(item, 3, None, '', f"On {' - '.join(parts[1:])}'s body once their questline ends (or if they die).")
        elif parts and parts[0].startswith('Teardrop Scarab'):
            reg = parts[0].partition(' - ')[2] or (parts[1] if len(parts) > 1 else '')
            add(item, 2, stage_of(reg), '', f"A Teardrop Scarab in {reg or 'the world'} drops it (the glowing beetle that runs off: hit it quickly).")
        elif parts and parts[0] not in regions and parts[0] != 'LD' and grace_in(parts[:1]):
            gd = grace_in(parts[:1])
            what = f"Defeat the {parts[-1]} in {gname[gd]}" if len(parts) > 1 else f"Found in {gname[gd]}"
            add(item, 0 if len(parts) > 1 else 2, stage_of(gregion.get(gd, '')), f"grace:{gname[gd]}", f"{what} ({gregion.get(gd, '')}).")
        elif parts and (parts[0] in regions or parts[0] == 'LD'):
            where, region = place(parts)
            add(item, 2, stage_of(region), f"grace:{gname[g]}" if g else '', f"Found in {where}.")
        elif parts and parts[0] in NOT_PEOPLE:
            continue
        elif parts:
            # An NPC: a quest reward or gift ("Millicent - Killed Sisters").
            who, cond = parts[0], ', '.join(parts[1:])
            add(item, 2, DLC_STAGE if t and t[0] == 61 else None, '', f"Given by {who}" + (f" ({cond.lower()})" if cond else "") + " during their questline.")
        elif g:
            add(item, 2, DLC_STAGE if t[0] == 61 else stage_of(reg), f"grace:{gname[g]}", f"In {reg}, around {gname[g]}.")

    # Shops: merchants and Enia's remembrance trades.
    for row, v in names_file('ShopLineupParam').items():
        br, item = split(v)
        if not br or br in ('Reversion', 'Alteration'): continue
        if br.startswith('Remembrance of') or br == 'Elden Remembrance':
            key = br[len('Remembrance of'):].strip() if br.startswith('Remembrance of') else br
            key = key[4:] if key.startswith('the ') else key
            st = next((s for k, s in REMEMBRANCE_STAGE.items() if k in key), DLC_STAGE)
            add(item, 0, st, 'grace:Table of Lost Grace', f"Trade the {br} to Finger Reader Enia (Roundtable Hold).")
            continue
        who, _, cond = br.partition(' - ')
        if who in NOT_PEOPLE: continue
        g, st = MERCHANT.get(who, (None, None))
        text = f"Sold by {who}" + (f" (after you give them the {cond})" if cond else "") + "."
        add(item, 2 if g else 4, st, f"grace:{g}" if g else '', text)

    # Enemy drops (last resort).
    for _, v in names_file('ItemLotParam_enemy').items():
        br, item = split(v)
        if br: add(item, 5, None, '', f"Dropped by {br} enemies (random drop).")

    from validate_quests import refdata
    real = refdata()[1]
    for item, ss in src.items():
        src[item] = [(a, b, c if not c.startswith('grace:') or c[6:].lower() in real else '', d) for a, b, c, d in ss]
    for item, (at, st, text) in OVERRIDE.items():
        if at.startswith('grace:') and at[6:].lower() not in real: at = ''
        src[item] = [(-1, st, at, text)]
    rows = []
    for item, ss in src.items():
        ss.sort(key=lambda s: (s[0], s[1]))
        best = ss[0]
        st = min((s[1] for s in ss if s[1] != 9), default=9)
        text = best[3]
        # A dungeon pickup has no grace nearby in the open world: name the dungeon from the item lot instead.
        if not text:
            text = next((s[3] for s in ss[1:] if s[3].startswith('Found in')), 'Lies in a dungeon (the waypoint shows where).').replace('Found in', 'Lies in', 1)
            ss = [x for x in ss if not x[3].startswith('Found in')]
        other = next((s[3] for s in ss[1:] if s[3] != text and s[0] != best[0]), None)
        if other: text += f" Also: {other}"
        rows.append(f"{item}\t{st if st != 9 else ''}\t{best[2]}\t{text}")
    rows.sort()
    open(os.path.join(ROOT, 'data', 'acquire.tsv'), 'w', encoding='utf-8', newline='\n').write('\n'.join(rows) + '\n')
    print(len(rows), 'items with a source')


if __name__ == '__main__':
    main()
