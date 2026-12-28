"""Where the recordings behind the game's sounds come from. All of them are CC0.

`fetch_sources.py` downloads them into assets/local, which git ignores; the
builders read them there. The files the game plays are cut from these and kept
in assets/audio, so nobody needs them just to play or build the game.
"""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LOCAL = ROOT / "assets/local/audio"

# github.com/sgossner: Versilian Community Sample Library and VSCO 2 Community Edition
INSTRUMENTS = LOCAL / "instruments"
INSTRUMENT_FOLDERS = {
    "VSCO-2-CE": [
        "Strings/Cello Section/susvib",
        "Strings/Viola Section/susvib",
        "Strings/Solo Contrabass/SusVib",
        "Woodwinds/Flute/expvib",
        "VSCO 1 Percussion/drums/other/ethnic/giant",
        "VSCO 1 Percussion/drums/other/ethnic/giant/mallet",
        "VSCO 1 Percussion/drums/other/ethnic/giant/sticks",
        "VSCO 1 Percussion/drums/tenor/tenor_higher",
        "VSCO 1 Percussion/varMetal/Gong",
    ],
    "VCSL": ["Chordophones/Zithers/Dan Tranh/Normal", "Idiophones/Struck Idiophones/Woodblock"],
}

# archive.org: the Red and SSE libraries (film effects of 1930-1990 from the
# University of Southern California, brought to light by Craig Smith) and The
# Designer's Choice (Nicholas A. Judy).
RECORDINGS = LOCAL / "recordings"
RECORDED = {
    "Red_Library_Animals_Horses_1": [
        "R12-55-Small Horse Whinnies.wav",
        "R12-57-Horses Snorting.wav",
        "R13-02-Scared Neighs.wav",
        "R13-04-Horse Snort.wav",
    ],
    "Red_Library_Animals_Horses_2": [
        "R13-66-Large Group of Horses.wav",
    ],
    "Red_Library_Animals_Horses_3": [
        "R14-11-Horses Running By Steady.wav",
        "R14-34-Horses Gallop Steady.wav",
    ],
    "Red_Library_Crashes": [
        "R16-01-Structure Falling.wav",
        "R29-04-Crashing Collapse of Wood Building.wav",
    ],
    "Red_Library_Creaks": [
        "R17-38-Wood Clattering.wav",
    ],
    "Red_Library_Crowds_Men": [
        "R07-44-Group of Men at a Fight.wav",
        "R07-58-Excited Men.wav",
    ],
    "Red_Library_Crowds_Outdoor": [
        "R21-07-Men Yelling While Fighting.wav",
        "R26-02-Excited Agitated Crowd Approaches.wav",
    ],
    "Red_Library_Fights": [
        "R15-20-Padded Hits.wav",
        "R15-29-Man Grunting in Pain.wav",
        "R16-09-Men Grunting and Shrieking.wav",
    ],
    "Red_Library_Foley_Props_1": [
        "R10-12-Heavy Leather and Wood Foley.wav",
        "R12-59-Saddle and Tack Foley.wav",
    ],
    "Red_Library_Footsteps_1": [
        "R10-09-Heavy Boots on Wooden Floor.wav",
    ],
    "Red_Library_Footsteps_2": [
        "R10-35-Footsteps in Deep Snow.wav",
    ],
    "Red_Library_Footsteps_3": [
        "R11-24-People Running Heavily.wav",
    ],
    "Red_Library_Footsteps_4": [
        "R16-16-Small Platoon Marching.wav",
        "R25-21-Muddy Footsteps with Bridle Rattles.wav",
    ],
    "Red_Library_Guns_Misc": [
        "R11-50-Cocking Rifle.wav",
        "R12-09-Rifle Shots, Natural Reverb.wav",
        "R28-36-Handling and Rattling Rifle.wav",
    ],
    "Red_Library_Metal": [
        "R17-13-Horse Tack.wav",
        "R17-14-Jingling Metal.wav",
    ],
    "Red_Library_Voices_Men_1": [
        "R21-08-Man Moans.wav",
        "R21-09-Man Screams.wav",
        "R21-11-Man Screams.wav",
        "R21-12-Two Men Fight Grunts.wav",
    ],
    "Red_Library_Voices_Men_2": [
        "R19-16-Male Grunts.wav",
        "R19-24-Men Cheer and Chant.wav",
        "R28-33-Man Long and Short Yells.wav",
    ],
    "Red_Library_Weapons_Swords": [
        "R26-26-Sword Fight.wav",
        "R26-27-Sword Whooshes.wav",
        "R26-30-Sword Stabs or Scrapes.wav",
        "R26-31-Large Sword Whooshes.wav",
        "R26-32-Single Sword Hits.wav",
        "R27-01-Large Sword Stab and Slide.wav",
        "R27-03-Large Sword Rings.wav",
    ],
    "SSE_Library_ANIMALS": [
        "HORSE/ANMLHors_Classic horse whinny_CS_USC.wav",
        "HORSE/ANMLHors_Int horse whinny; some distortion_CS_USC.wav",
    ],
    "SSE_Library_CROWDS": [
        "BATTLE/CRWDBatl-SWORDS_Large crowd fighting indoors with swords_CS_USC.wav",
        "BATTLE/CRWDBatl-SWORDS_Large crowd fighting outdoors with swords_CS_USC.wav",
        "BATTLE/CRWDBatl_Group of men yelling with sword fight clicking_CS_USC.wav",
        "BATTLE/CRWDBatl_Sword fight clicking with groans_CS_USC.wav",
        "PANIC/CRWDPanic_Medium distance panic crowd screams as it_CS_USC.wav",
        "REACTION/CRWDReac_Horrified crowd reaction; exterior_CS_USC.wav",
    ],
    "SSE_Library_DESTRUCTION": [
        "COLLAPSE/DESTRClpse_Wooden building collapses quickly_CS_USC.wav",
    ],
    "SSE_Library_FIGHT": [
        "BODYFALL/FGHTBf_Body falls on dirt; grunts_CS_USC.wav",
    ],
    "SSE_Library_GUNS": [
        "ANTIQUE/GUNAntq_Flintlock fire_CS_USC.wav",
        "ANTIQUE/GUNAntq_Flintlock rifle fire_CS_USC.wav",
        "ANTIQUE/GUNAntq_Musket shots_CS_USC.wav",
        "CANNON/GUNCano_Distant cannon fire_CS_USC.wav",
    ],
    "SSE_Library_METAL": [
        "IMPACT/METLImpt_Misc metal hitting metal; good tone; bad_CS_USC.wav",
    ],
    "SSE_Library_WEAPONS": [
        "ARROW/WEAPArro_Five arrows whoosh by_CS_USC.wav",
        "ARROW/WEAPArro_Hard arrow thud into wooden po_CS_USC.wav",
        "ARROW/WEAPArro_Hard arrow thuds into soft wood_CS_USC.wav",
        "ARROW/WEAPArro_Shooting arrows from bow; indoors_CS_USC.wav",
        "ARROW/WEAPArro_Shooting person with arrow_CS_USC.wav",
    ],
    "designers-choice-complete": [
        "BIRDS/CROW/BIRDCrow-Samsung Galaxy Smartphone, CU and Distant_American, Cawing, Faint Cicada Hiss_The Designer's Choice_GNRL1.wav",
        "BIRDS/CROW/BIRDCrow-Samsung Galaxy Smartphone, CU_Angry Crows, Cawing, Fighting_The Designer's Choice_GNRL1.wav",
        "CLOTH/FLAP/CLOTHFlp-Blue Snowball Microphone, CU_Flag, Large, Flapping_Nicholas Judy_TDC.wav",
        "FOOTSTEPS/HUMAN/FEETHmn-Samsung Galaxy Smartphone, CU_Footsteps, Snow, Crunchy_Nicholas Judy_TDC.wav",
        "MUSICAL/PERCUSSION/MUSCPerc-Samsung Galaxy Smartphone, CU_Bass Drum, Bang, Hit_Nicholas Judy_TDC.wav",
        "VOICES/SCREAM/VOXScrm-CU_Scream, Angry, Man_Nicholas Judy_TDC.wav",
        "VOICES/SCREAM/VOXScrm-CU_Scream, Man 01_Nicholas Judy_TDC.wav",
        "VOICES/SCREAM/VOXScrm-CU_Scream, Man 02_Nicholas Judy_TDC.wav",
        "WEAPONS/SWORD/WEAPSwrd-Samsung Galaxy Smartphone, CU_Swords Fighting_Nicholas Judy_TDC.wav",
        "WEAPONS/SWORD/WEAPSwrd-Samsung Galaxy Smartphone_Sword, Hits, Scrapes, Shings_Nicholas Judy_TDC.wav",
        "WOOD/BREAK/WOODBrk-Blue Snowball Microphone, CU_Branch, Snaps, Crackles_Nicholas Judy_TDC.wav",
        "WOOD/BREAK/WOODBrk-Blue Snowball Microphone, CU_Twig, Small Medium, Breaks_Nicholas Judy_TDC.wav",
        "WOOD/IMPACT/WOODImpt-Samsung Galaxy Smartphone, CU_Board Hits_Nicholas Judy_TDC.wav",
    ],
}
