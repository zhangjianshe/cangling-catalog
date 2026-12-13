#!/bin/sh
# 构建 cangling-catalog 私有精简版 GDAL 3.10.3（开启 GTiff + COG + WEBP + PNG + JPEG + GeoJSON/GPKG/Shapefile）
set -eu

cangling_gdal_prefix=${1:-/opt/cangling/gdal-3.10.3}
cangling_gdal_jobs=${GDAL_BUILD_JOBS:-4}
cangling_gdal_work=$(mktemp -d /tmp/cangling-gdal.XXXXXX)
trap 'rm -rf "$cangling_gdal_work"' EXIT HUP INT TERM

curl --proto '=https' --tlsv1.2 --connect-timeout 15 --max-time 180 -fsSL \
  https://download.osgeo.org/gdal/3.10.3/gdal-3.10.3.tar.xz -o "$cangling_gdal_work/gdal.tar.xz"
printf '%s  %s\n' 335a8d2c7567d783563d3fed37e8b58d72d9c1723f6fd1d8c299fe4c0d936781 "$cangling_gdal_work/gdal.tar.xz" | sha256sum -c -
tar -xf "$cangling_gdal_work/gdal.tar.xz" -C "$cangling_gdal_work"

cmake -S "$cangling_gdal_work/gdal-3.10.3" -B "$cangling_gdal_work/build" \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_INSTALL_PREFIX="$cangling_gdal_prefix" \
  -DCMAKE_INSTALL_LIBDIR=lib \
  -DBUILD_APPS=OFF \
  -DBUILD_TESTING=OFF \
  -DGDAL_BUILD_OPTIONAL_DRIVERS=OFF \
  -DOGR_BUILD_OPTIONAL_DRIVERS=OFF \
  -DGDAL_USE_WEBP=ON \
  -DGDAL_ENABLE_DRIVER_GTIFF=ON \
  -DGDAL_ENABLE_DRIVER_COG=ON \
  -DGDAL_ENABLE_DRIVER_WEBP=ON \
  -DGDAL_ENABLE_DRIVER_PNG=ON \
  -DGDAL_ENABLE_DRIVER_JPEG=ON \
  -DOGR_ENABLE_DRIVER_GEOJSON=ON \
  -DOGR_ENABLE_DRIVER_GPKG=ON \
  -DOGR_ENABLE_DRIVER_SHAPE=ON

cmake --build "$cangling_gdal_work/build" -j "$cangling_gdal_jobs"
cmake --install "$cangling_gdal_work/build"
